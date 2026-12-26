// 只在进程测试中使用。先报告 PID，再等待固定时间，父进程异常退出时也有上限。
if (args is not ["short" or "long"]) return 2;
Console.WriteLine(Environment.ProcessId);
Thread.Sleep(args[0] == "short" ? 1000 : 60000);
return 0;
