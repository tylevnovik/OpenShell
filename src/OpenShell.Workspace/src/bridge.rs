use crate::Entry;
use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
};

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Favorite {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Deserialize)]
pub struct Recoverable {
    pub id: String,
    pub path: String,
    pub time: i64,
    pub dir: bool,
    pub size: Option<u64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RecoveryPage {
    pub recoverable: Vec<Recoverable>,
    pub offset: usize,
    pub total: usize,
    pub page_size: usize,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Data {
    #[serde(flatten)]
    pub recovery: RecoveryPage,
    pub version: u32,
    pub providers: Vec<String>,
    pub endpoints: Vec<String>,
    pub commands: Vec<String>,
    pub favorites: Vec<Favorite>,
    pub items: Vec<Entry>,
    pub truncated: bool,
    pub text: String,
    pub png: Option<String>,
    pub output: String,
    pub error: String,
    pub exit_code: i32,
    pub location: String,
    pub language: String,
    pub suggestions: Vec<String>,
    pub path: String,
    pub operation: String,
    pub bytes_transferred: u64,
}

#[derive(Debug, Default, Deserialize)]
pub struct TransferProgress {
    pub name: String,
    pub completed: u64,
    pub total: Option<u64>,
    pub paused: bool,
}

impl TransferProgress {
    pub fn fraction(&self) -> Option<f32> {
        self.total
            .filter(|&n| n > 0)
            .map(|n| (self.completed.min(n) as f64 / n as f64) as f32)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Response {
    pub id: u64,
    ok: bool,
    #[serde(default)]
    progress: Option<TransferProgress>,
    #[serde(default)]
    cancelled: bool,
    #[serde(default)]
    pub data: Data,
    #[serde(default)]
    pub can_undo: bool,
    #[serde(default)]
    pub can_redo: bool,
    #[serde(default)]
    error: String,
}

type Completion = async_channel::Sender<Result<Response>>;
struct Reply {
    complete: Completion,
    progress: Option<async_channel::Sender<TransferProgress>>,
}

impl From<Completion> for Reply {
    fn from(complete: Completion) -> Self {
        Self {
            complete,
            progress: None,
        }
    }
}
#[derive(Default)]
struct Pending {
    closed: bool,
    requests: HashMap<u64, Reply>,
}
type Waiting = Arc<Mutex<Pending>>;

fn register(waiting: &Waiting, id: u64, reply: Reply) -> bool {
    // 状态与请求表由同一把锁保护。读线程退出和写线程注册之间没有悬挂窗口。
    let mut pending = waiting.lock().unwrap();
    if pending.closed {
        let _ = reply
            .complete
            .try_send(Err(anyhow!("后台已退出 / Backend exited")));
        return false;
    }
    // 服务端的有界队列容量为 32。保留空间，避免暂停传输时积压的读取挡住控制消息。
    if pending.requests.len() >= 24 {
        let _ = reply
            .complete
            .try_send(Err(anyhow!("后台繁忙 / Backend busy")));
        return false;
    }
    pending.requests.insert(id, reply);
    true
}

enum Wire {
    Call(u64, Value, Reply),
    Control(u64, &'static str),
    #[cfg(feature = "development")]
    InterruptForTest,
}

#[derive(Clone)]
pub struct Client {
    tx: mpsc::Sender<Wire>,
    next: Arc<AtomicU64>,
    closed: async_channel::Receiver<()>,
}

pub struct Call {
    id: u64,
    rx: async_channel::Receiver<Result<Response>>,
    tx: mpsc::Sender<Wire>,
    done: bool,
}

impl Call {
    pub fn id(&self) -> u64 {
        self.id
    }
    pub async fn wait(mut self) -> Result<Response> {
        let response = self
            .rx
            .recv()
            .await
            .context("后台连接已断开 / Backend disconnected")?;
        self.done = true;
        response
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        if !self.done {
            let _ = self.tx.send(Wire::Control(self.id, "cancel"));
        }
    }
}

impl Client {
    // 查找同目录的受信任程序，绝不在当前浏览位置或 PATH 中搜索可执行文件。
    pub fn installed() -> Result<Self> {
        Ok(Self::new(Self::binary()?, None))
    }
    pub fn binary() -> Result<PathBuf> {
        let exe = std::env::current_exe()?;
        let name = format!("openshell-cli{}", std::env::consts::EXE_SUFFIX);
        let path = exe.with_file_name(&name);
        #[cfg(any(debug_assertions, feature = "development"))]
        let path = if !path.is_file() {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .ancestors()
                .nth(2)
                .unwrap();
            root.join("artifacts/bin/OpenShell")
                .join(if cfg!(debug_assertions) {
                    "Debug"
                } else {
                    "Release"
                })
                .join(name)
        } else {
            path
        };
        Ok(path)
    }

    pub fn new(binary: PathBuf, home: Option<PathBuf>) -> Self {
        let (tx, rx) = mpsc::channel();
        let (notify, closed) = async_channel::bounded(1);
        thread::spawn(move || {
            let mut session: Option<Process> = None;
            while let Ok(frame) = rx.recv() {
                match frame {
                    Wire::Call(id, mut request, reply) => {
                        if reply.complete.is_closed() {
                            continue;
                        }
                        request["id"] = id.into();
                        let data = match Self::frame(&request) {
                            Ok(bytes) => bytes,
                            Err(error) => {
                                let _ = reply.complete.try_send(Err(error));
                                continue;
                            }
                        };
                        if session.as_mut().is_none_or(|s| s.closed()) {
                            session = match Process::start(&binary, &home, notify.clone()) {
                                Ok(s) => Some(s),
                                Err(err) => {
                                    let _ = reply.complete.try_send(Err(err));
                                    continue;
                                }
                            };
                        }
                        let s = session.as_mut().unwrap();
                        if !register(&s.waiting, id, reply) {
                            continue;
                        }
                        if let Err(err) = s.send(&data) {
                            s.fail(&err.to_string());
                            session = None;
                        }
                    }
                    #[cfg(feature = "development")]
                    Wire::InterruptForTest => {
                        if let Some(s) = &mut session {
                            let _ = s.child.kill();
                        }
                    }
                    Wire::Control(id, op) => {
                        if let Some(s) = &mut session
                            && s.waiting.lock().unwrap().requests.contains_key(&id)
                        {
                            let data = format!("{{\"id\":{id},\"op\":\"{op}\"}}\n");
                            if let Err(error) = s.send(data.as_bytes()) {
                                s.fail(&error.to_string());
                                session = None;
                            }
                        }
                    }
                }
            }
        });
        Self {
            tx,
            closed,
            next: Arc::new(AtomicU64::new(1)),
        }
    }

    fn frame(request: &Value) -> Result<Vec<u8>> {
        // 服务端以 UTF-16 码元计数。绝大多数请求只需检查 UTF-8 长度。
        let mut data = serde_json::to_vec(request)?;
        if data.len() > 256 * 1024
            && std::str::from_utf8(&data)?.encode_utf16().count() > 256 * 1024
        {
            bail!("请求过长，请分批操作 / Request too large. Try a smaller selection.")
        }
        data.push(b'\n');
        Ok(data)
    }

    pub fn request(&self, request: Value) -> Call {
        self.send_request(request, None)
    }

    pub fn transfer(
        &self,
        mut request: Value,
        paused: bool,
    ) -> (Call, async_channel::Receiver<TransferProgress>) {
        let (tx, rx) = async_channel::bounded(1);
        request["progress"] = true.into();
        request["paused"] = paused.into();
        (self.send_request(request, Some(tx)), rx)
    }

    pub fn pause(&self, id: u64, paused: bool) {
        let _ = self
            .tx
            .send(Wire::Control(id, if paused { "pause" } else { "resume" }));
    }

    fn send_request(
        &self,
        request: Value,
        progress: Option<async_channel::Sender<TransferProgress>>,
    ) -> Call {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = async_channel::bounded(1);
        let _ = self.tx.send(Wire::Call(
            id,
            request,
            Reply {
                complete: tx,
                progress,
            },
        ));
        Call {
            id,
            rx,
            tx: self.tx.clone(),
            done: false,
        }
    }

    pub fn disconnections(&self) -> async_channel::Receiver<()> {
        self.closed.clone()
    }

    #[cfg(feature = "development")]
    pub fn interrupt_for_test(&self) {
        let _ = self.tx.send(Wire::InterruptForTest);
    }

    pub fn cancel(&self, id: u64) {
        let _ = self.tx.send(Wire::Control(id, "cancel"));
    }
}

struct Process {
    child: Child,
    input: Option<ChildStdin>,
    waiting: Waiting,
    reader: thread::JoinHandle<()>,
}

impl Process {
    fn start(
        binary: &PathBuf,
        home: &Option<PathBuf>,
        notify: async_channel::Sender<()>,
    ) -> Result<Self> {
        if !binary.is_absolute() {
            bail!("Expected an absolute backend path.");
        }
        let mut command = Command::new(binary);
        command
            .arg("--desktop-bridge")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(home) = home {
            command.env("OPENSHELL_HOME", home);
        }
        if let Some(dir) = binary.parent() {
            command.current_dir(dir);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        let mut child = command
            .spawn()
            .with_context(|| format!("无法启动 / Cannot start {}", binary.display()))?;
        let input = child.stdin.take();
        let output = child.stdout.take().unwrap();
        let waiting = Waiting::default();
        let outstanding = waiting.clone();
        let reader = thread::spawn(move || {
            let reason = read_replies(output, &outstanding)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_else(|| "后台已退出 / Backend exited".into());
            fail_all(&outstanding, &reason);
            let _ = notify.try_send(());
        });
        Ok(Self {
            child,
            input,
            waiting,
            reader,
        })
    }

    fn closed(&mut self) -> bool {
        self.waiting.lock().unwrap().closed || self.child.try_wait().ok().flatten().is_some()
    }
    fn fail(&mut self, reason: &str) {
        fail_all(&self.waiting, reason);
    }
    fn send(&mut self, data: &[u8]) -> Result<()> {
        self.input.as_mut().unwrap().write_all(data)?;
        Ok(())
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        drop(self.input.take());
        // 正常 EOF 给后台释放资源的机会。协议损坏或卡住时仍要能启动下一个会话。
        for _ in 0..100 {
            if !matches!(self.child.try_wait(), Ok(None)) {
                break;
            }
            if self.reader.is_finished() {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(20));
        }
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
        self.fail("Backend stopped");
    }
}

fn fail_all(waiting: &Waiting, reason: &str) {
    let pending = {
        let mut state = waiting.lock().unwrap();
        state.closed = true;
        std::mem::take(&mut state.requests)
    };
    for (_, reply) in pending {
        let _ = reply.complete.try_send(Err(anyhow!(reason.to_owned())));
    }
}

fn read_replies(output: impl Read, waiting: &Waiting) -> Result<()> {
    let mut reader = BufReader::new(output);
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        if reader
            .by_ref()
            .take(64 * 1024 * 1024)
            .read_until(b'\n', &mut bytes)?
            == 0
        {
            break;
        }
        if !bytes.ends_with(b"\n") {
            bail!("Incomplete or oversized reply");
        }
        let response: Response = serde_json::from_slice(&bytes)?;
        if response.id == 0 {
            bail!("Invalid backend frame: {}", response.error)
        }
        // 独立的进度通道只保留最近一帧，永远不能挤掉最终结果，也不能阻塞标准输出读取。
        if let Some(update) = response.progress {
            let state = waiting.lock().unwrap();
            if let Some(tx) = state
                .requests
                .get(&response.id)
                .and_then(|r| r.progress.as_ref())
            {
                let _ = tx.force_send(update);
            }
            continue;
        }
        let tx = waiting.lock().unwrap().requests.remove(&response.id);
        if let Some(tx) = tx {
            let result = if response.ok {
                Ok(response)
            } else if response.cancelled {
                Err(anyhow!("已取消 / Cancelled"))
            } else {
                Err(anyhow!(response.error))
            };
            let _ = tx.complete.try_send(result);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn progress_is_coalesced_separately_from_the_result() {
        let waiting = Waiting::default();
        let (complete, result) = async_channel::bounded(1);
        let (tx, progress) = async_channel::bounded(1);
        assert!(register(
            &waiting,
            9,
            Reply {
                complete,
                progress: Some(tx)
            }
        ));
        let mut frames = String::new();
        for completed in 0..500 {
            let frame = json!({"id":9,"ok":true,"progress":{"name":"中文","total":500,"completed":completed,"paused":completed==499}});
            frames.push_str(&format!("{frame}\n"));
        }
        frames.push_str("{\"id\":9,\"ok\":true,\"canUndo\":true}\n");
        read_replies(frames.as_bytes(), &waiting).unwrap();
        let last = progress.try_recv().unwrap();
        assert_eq!(last.completed, 499);
        assert!(last.paused);
        assert!(last.fraction().unwrap() > 0.99);
        assert!(progress.try_recv().is_err());
        assert!(result.try_recv().unwrap().unwrap().can_undo);
        assert!(waiting.lock().unwrap().requests.is_empty());
    }

    #[test]
    fn too_many_requests_dont_block_controls_or_drop_active_sessions() {
        let waiting = Waiting::default();
        for id in 1..=24 {
            let (tx, _rx) = async_channel::bounded(1);
            assert!(register(&waiting, id, tx.into()));
        }
        let (tx, rx) = async_channel::bounded(1);
        assert!(!register(&waiting, 25, tx.into()));
        assert!(rx.try_recv().unwrap().is_err());
        let state = waiting.lock().unwrap();
        assert!(!state.closed);
        assert_eq!(state.requests.len(), 24);
    }

    #[test]
    fn closed_output_never_accepts_another_waiter() {
        let waiting = Waiting::default();
        let (tx, rx) = async_channel::bounded(1);
        assert!(register(&waiting, 1, tx.into()));
        fail_all(&waiting, "test shutdown");
        assert!(rx.try_recv().unwrap().is_err());
        let (tx, late) = async_channel::bounded(1);
        assert!(!register(&waiting, 2, tx.into()));
        assert!(late.try_recv().unwrap().is_err());
    }

    #[test]
    fn oversized_request_fails_before_starting_the_session() {
        let dir = tempfile::tempdir().unwrap();
        let client = Client::new(dir.path().join("unavailable"), None);
        let big = client.request(json!({"op":"command", "text":"x".repeat(256*1024)}));
        let error = futures_lite::future::block_on(big.wait()).unwrap_err();
        assert!(error.to_string().contains("too large"));
        let next = client.request(json!({"op":"hello"}));
        let error = futures_lite::future::block_on(next.wait()).unwrap_err();
        assert!(error.to_string().contains("Cannot start"));
    }

    #[test]
    fn broken_frames_and_missing_programs_do_not_hang() {
        let waiting = Waiting::default();
        for invalid in [b"broken\n".as_slice(), b"{\"id\":1,\"ok\":true}".as_slice()] {
            assert!(read_replies(invalid, &waiting).is_err());
        }
        let dir = tempfile::tempdir().unwrap();
        let client = Client::new(dir.path().join("unavailable"), Some(dir.path().to_owned()));
        for _ in 0..2 {
            assert!(
                futures_lite::future::block_on(client.request(json!({"op":"hello"})).wait())
                    .is_err()
            );
        }
    }

    #[test]
    fn replies_are_correlated_and_errors_do_not_poison_following_requests() {
        let waiting = Waiting::default();
        let (a, first) = async_channel::bounded(1);
        let (b, second) = async_channel::bounded(1);
        assert!(register(&waiting, 11, a.into()));
        assert!(register(&waiting, 12, b.into()));
        let input=b"{\"id\":12,\"ok\":false,\"error\":\"not here\"}\n{\"id\":11,\"ok\":true,\"data\":{\"version\":1}}\n";
        read_replies(input.as_slice(), &waiting).unwrap();
        assert_eq!(first.recv_blocking().unwrap().unwrap().data.version, 1);
        assert!(second.recv_blocking().unwrap().is_err());
        assert!(waiting.lock().unwrap().requests.is_empty());
    }
}
