use crate::{app::*, commands::Action, glass, platform, ws};
use Cmd::*;
use glass::{
    Choice, ControlStyle, Glass, Palette, Placement, action_menu,
    components::{
        Labels, bold, caption_controls, col, gap, hairline, icon, row, rule, tap, text, tint,
    },
    gpui::{
        assets::IconName as Icon,
        component::{TitleBar, input::Input, scroll::Scrollbar, tooltip::Tooltip},
        prelude::*,
        *,
    },
    surfaces::{panel, search_field, sidebar, toolbar},
};
use ws::{Field, Kind, Travel};

mod chrome;
mod entries;
mod inspector;
use inspector::mark;
mod overlays;
mod prompt;

impl Cmd {
    fn icon(self) -> Icon {
        match self {
            Back => Icon::ArrowLeft,
            Forward => Icon::ArrowRight,
            Up => Icon::ArrowUp,
            Refresh => Icon::RefreshCw,
            Address => Icon::Pencil,
            Filter => Icon::Search,
            Search => Icon::FolderSearch,
            Palette => Icon::Command,
            Console => Icon::SquareTerminal,
            Settings => Icon::Settings2,
            Tasks => Icon::Activity,
            Recovery => Icon::Trash,
            Help => Icon::Keyboard,
            NewTab => Icon::Plus,
            CloseTab => Icon::X,
            NewWindow => Icon::AppWindow,
            Split => Icon::Columns2,
            NextPane => Icon::ArrowLeftRight,
            Sidebar => Icon::PanelLeft,
            Inspector => Icon::PanelRight,
            Grid => Icon::LayoutGrid,
            List => Icon::List,
            Hidden => Icon::Eye,
            Compact => Icon::TextAlignJustify,
            NewFolder => Icon::FolderPlus,
            NewFile => Icon::FilePlus,
            Open => Icon::FolderOpen,
            OpenFolder => Icon::FolderOpenDot,
            OpenZip => Icon::FileArchive,
            Compress => Icon::FolderArchive,
            Extract => Icon::ArchiveRestore,
            OpenWith => Icon::ExternalLink,
            OpenInTab => Icon::PanelTopOpen,
            Reveal => Icon::FolderSearch2,
            Favorite => Icon::Star,
            QuickLook => Icon::ScanEye,
            Properties => Icon::Info,
            Copy => Icon::Copy,
            Cut => Icon::Scissors,
            Paste => Icon::Clipboard,
            CopyPath => Icon::CopyPlus,
            CopyTo => Icon::FolderInput,
            MoveTo => Icon::MoveRight,
            Shortcut => Icon::Link2,
            Rename => Icon::TextCursorInput,
            Trash => Icon::Trash,
            Delete => Icon::OctagonX,
            Undo => Icon::Undo2,
            Redo => Icon::Redo2,
            SelectAll => Icon::SquareCheckBig,
            Invert => Icon::FlipHorizontal2,
            Clear => Icon::SquareX,
            SelectLocation => Icon::MapPin,
            ClearOutput => Icon::ListX,
            CopyOutput => Icon::ClipboardCopy,
            Pause => Icon::CirclePause,
            StopLoading | Cancel => Icon::CircleStop,
        }
    }
}

#[derive(Clone, Copy)]
struct Layout {
    width: f32,
    height: f32,
    margin: f32,
    gutter: f32,
    side: f32,
    rail: bool,
    detail: f32,
    content: f32,
    pane: f32,
    compact: bool,
}
impl Layout {
    fn measure(width: f32, height: f32, prefs: &ws::Preferences, split: bool) -> Self {
        let compact = height < 610.;
        let margin = if width < 940. || compact { 10. } else { 16. };
        let gutter = if compact { 8. } else { 12. };
        let rail = width < 960. || split && width < 1180.;
        let side = if !prefs.sidebar {
            0.
        } else if rail {
            60.
        } else {
            (width * 0.167).clamp(176., 222.)
        };
        let content = width - 2. * margin - if side > 0. { side + gutter } else { 0. };
        let detail = if prefs.inspector && content >= if split { 1220. } else { 850. } {
            (width * 0.205).clamp(235., 314.)
        } else {
            0.
        };
        let body = content - if detail > 0. { detail + gutter } else { 0. };
        let pane = if split { (body - gutter) * 0.5 } else { body };
        Self {
            width,
            height,
            margin,
            gutter,
            side,
            rail,
            detail,
            content,
            pane,
            compact,
        }
    }
    fn title(self) -> f32 {
        if self.compact { 44. } else { 56. }
    }
}

fn palette(cx: &App) -> Palette {
    let mut p = Palette::get(cx);
    let values = if p.dark {
        [
            0x10252d, 0x1a262e, 0x23333c, 0x374852, 0x30404a, 0xeef7fa, 0xb1c2cb, 0x93abb8,
            0x58dacf, 0x213840, 0x1b484c,
        ]
    } else {
        [
            0xe0f1f3, 0xffffff, 0xf3f7fa, 0xd5e1e7, 0xe6eef1, 0x172f40, 0x526a79, 0x667d8a,
            0x007a79, 0xf1f7f9, 0xdef4f1,
        ]
    };
    [
        p.canvas, p.sheet, p.soft, p.border, p.divider, p.ink, p.muted, p.faint, p.blue, p.hover,
        p.selected,
    ] = values;
    p
}

fn bytes(count: u64) -> String {
    let mut n = count as f64;
    for unit in ["B", "KB", "MB", "GB", "TB", "PB", "EB"] {
        if n < 1024. {
            return if n >= 100. || unit == "B" {
                format!("{n:.0} {unit}")
            } else {
                format!("{n:.1} {unit}")
            };
        }
        n /= 1024.;
    }
    count.to_string()
}
fn stamp(t: Option<i64>, offset: time::UtcOffset) -> String {
    use time::{OffsetDateTime, macros::format_description};
    t.and_then(|n| OffsetDateTime::from_unix_timestamp(n).ok())
        .and_then(|dt| dt.checked_to_offset(offset))
        .and_then(|dt| {
            dt.format(format_description!("[year]-[month]-[day]  [hour]:[minute]"))
                .ok()
        })
        .unwrap_or_else(|| "—".into())
}

fn surface(p: Palette) -> Div {
    col()
        .min_w_0()
        .min_h_0()
        .rounded(p.radius(12., 21.))
        .bg(rgb(p.sheet))
        .shadow(p.floating_shadow(true))
        .overflow_hidden()
}
fn section(label: &'static str, p: Palette) -> Div {
    bold(label, 11.5, p.faint)
        .truncate()
        .px(px(10.))
        .py(px(5.))
        .flex_shrink_0()
}

fn hint(d: Stateful<Div>, label: impl Into<SharedString>) -> Stateful<Div> {
    let label = label.into();
    d.aria_label(label.clone())
        .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx))
}

fn probe(d: Div, _name: impl Into<String>) -> Div {
    #[cfg(feature = "capture")]
    {
        let name = _name.into();
        d.on_children_prepainted(move |bounds, _, cx| glass::capture::record(&name, &bounds, cx))
    }
    #[cfg(not(feature = "capture"))]
    d
}

fn control(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    glyph: Icon,
    selected: bool,
    p: Palette,
) -> Stateful<Div> {
    hint(tap(id), label)
        .relative()
        .size(px(32.))
        .flex_shrink_0()
        .justify_center()
        .rounded(p.radius(7., 16.))
        .when(selected, |d| {
            d.bg(if p.dark {
                tint(p.blue, 34)
            } else {
                rgb(p.selected)
            })
        })
        .with_feedback(p.feedback())
        .child(icon(glyph, 17., if selected { p.blue } else { p.ink }))
}

impl Workspace {
    fn tool(&self, cmd: Cmd, p: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let active = match cmd {
            Favorite => self.starred(),
            Split => self.tab().right.is_some(),
            List => !self.pane().route.grid,
            Grid => self.pane().route.grid,
            Inspector => self.prefs.inspector,
            Hidden => self.prefs.hidden,
            Console => self.console_open,
            Tasks => self.running.is_some(),
            _ => false,
        };
        let glyph = match cmd {
            Pause if self.running.as_ref().is_some_and(|job| job.paused) => Icon::CirclePlay,
            Hidden if self.prefs.hidden => Icon::EyeOff,
            _ => cmd.icon(),
        };
        let id = ("command", cmd as usize);
        let name = self.tip(cmd);
        if !self.allowed(cmd) {
            return row()
                .id(id)
                .size(px(32.))
                .justify_center()
                .flex_shrink_0()
                .opacity(0.32)
                .aria_label(name)
                .child(icon(glyph, 17., p.muted));
        }
        control(id, name, glyph, active, p).on_click(cx.listener(move |this, _, w, cx| {
            cx.stop_propagation();
            this.dispatch(cmd, w, cx);
        }))
    }

    fn button(
        &self,
        id: &'static str,
        cmd: Cmd,
        primary: bool,
        p: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let color = if primary { 0xffffff } else { p.blue };
        let label = self.label(cmd);
        hint(tap(id), self.tip(cmd))
            .relative()
            .h(px(33.))
            .flex_shrink_0()
            .px(px(13.))
            .gap(px(6.))
            .rounded(p.radius(7., 18.))
            .bg(if primary {
                rgb(0x007e7c)
            } else {
                tint(p.blue, 24)
            })
            .with_feedback(p.feedback())
            .child(icon(cmd.icon(), 16., color))
            .child(bold(label, 13., color))
            .on_click(cx.listener(move |this, _, w, cx| {
                cx.stop_propagation();
                this.dispatch(cmd, w, cx);
            }))
    }

    fn menu(
        &self,
        name: &'static str,
        label: &'static str,
        items: &[Cmd],
        p: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let actions = items
            .iter()
            .map(|&cmd| {
                if self.allowed(cmd) {
                    Choice::command(self.label(cmd), cmd).hint(cmd.key())
                } else {
                    Choice::disabled(self.label(cmd).into())
                }
            })
            .collect();
        let menu = action_menu(
            name,
            label,
            actions,
            cx.listener(|this, cmd: &Cmd, w, cx| this.dispatch(*cmd, w, cx)),
        )
        .command_icon(Icon::Ellipsis)
        .top_inset(44.)
        .probe(name);
        row()
            .size(px(32.))
            .justify_center()
            .rounded(p.radius(7., 16.))
            .flex_shrink_0()
            .child(menu)
    }

    fn empty(
        &self,
        glyph: Icon,
        title: &'static str,
        detail: impl Into<SharedString>,
        p: Palette,
    ) -> Div {
        col()
            .flex_1()
            .items_center()
            .justify_center()
            .px(px(16.))
            .gap(px(7.))
            .text_center()
            .child(icon(glyph, 31., p.faint))
            .child(bold(title, 15., p.ink))
            .child(text(detail, 13., p.muted).max_w(px(390.)).line_clamp(3))
    }
}

impl Render for Workspace {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_clip();
        let p = palette(cx);
        let size = w.viewport_size();
        let layout = Layout::measure(
            size.width.into(),
            size.height.into(),
            &self.prefs,
            self.tab().right.is_some(),
        );
        let tab = &mut self.tabs[self.active];
        if !tab.left.route.grid && tab.right.as_ref().is_none_or(|pane| !pane.route.grid) {
            self.thumbnails.stop();
        }
        for pane in std::iter::once(&mut tab.left).chain(&mut tab.right) {
            let columns = if pane.route.grid {
                ((layout.pane - 20.) / 123.).floor().max(2.) as usize
            } else {
                1
            };
            if columns != pane.columns {
                pane.columns = columns;
                pane.show_cursor();
            }
        }
        let notification = self.notice.layer(
            Placement::Workspace {
                sidebar: layout.side,
            },
            w,
            cx,
            |this| &mut this.notice,
        );
        let decision = self.confirm.layer(w, cx, Self::answer);
        let tab = self.tab();
        let panes = probe(
            row()
                .min_h_0()
                .flex_1()
                .w_full()
                .gap(px(layout.gutter))
                .child(self.folder(&tab.left, layout, p, cx))
                .children(
                    tab.right
                        .as_ref()
                        .map(|pane| self.folder(pane, layout, p, cx)),
                )
                .when(layout.detail > 0., |d| {
                    d.child(self.inspector(layout, p, cx))
                }),
            "panes",
        );
        let main = col()
            .h_full()
            .flex_1()
            .gap(px(layout.gutter))
            .child(self.navigation(layout, p, cx))
            .child(panes)
            .child(self.prompt(layout, p, w, cx));
        let workspace = row()
            .w_full()
            .flex_1()
            .min_h_0()
            .gap(px(layout.gutter))
            .px(px(layout.margin))
            .pb(px(layout.margin))
            .when(layout.side > 0., |d| d.child(self.sidebar(layout, p, cx)))
            .child(main);
        col()
            .id("workspace")
            .relative()
            .size_full()
            .overflow_hidden()
            .font_family("Segoe UI")
            .text_color(rgb(p.ink))
            .bg(rgb(p.canvas))
            .text_size(px(14.))
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key))
            .when(p.glass, |d| {
                d.child(
                    img(self.backgrounds[p.dark as usize].clone())
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(ObjectFit::Cover),
                )
            })
            .child(self.header(layout, p, w, cx))
            .child(workspace)
            .children(notification)
            .children(self.overlay(layout, p, cx))
            .children(decision)
    }
}

#[cfg(test)]
mod tests {
    use super::{Layout, ws};
    #[test]
    fn both_panes_fit_even_with_the_sidebar() {
        for width in (720..=2560).step_by(8) {
            for split in [false, true] {
                let layout =
                    Layout::measure(width as f32, 470., &ws::Preferences::default(), split);
                assert!(layout.pane >= 300.);
                assert!(layout.content >= 610.);
            }
        }
    }
}
