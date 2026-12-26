use super::*;

impl Workspace {
    pub fn menu_items(&self) -> Vec<Cmd> {
        let items = if self.pane().listing.selected.is_empty() {
            &[
                NewFolder, NewFile, Paste, Undo, Redo, SelectAll, CopyPath, Search, Refresh,
                Properties,
            ][..]
        } else {
            &[
                Open, QuickLook, OpenInTab, OpenWith, Reveal, Extract, Compress, Cut, Copy,
                CopyPath, Rename, CopyTo, MoveTo, Shortcut, Properties, Trash, Delete,
            ][..]
        };
        items
            .iter()
            .copied()
            .filter(|&cmd| self.allowed(cmd))
            .collect()
    }

    pub fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.confirm.active() {
            if let Some(accept) = self.confirm.key(event, w, cx) {
                self.answer(accept, w, cx);
            }
            return;
        }
        let key = event.keystroke.key.as_str();
        let m = event.keystroke.modifiers;
        let ctrl = m.control;
        let shift = m.shift;
        let alt = m.alt;
        let editing = [&self.form, &self.shell, &self.query, &self.address]
            .into_iter()
            .find(|f| f.focus_handle(cx).is_focused(w));
        if editing.is_some_and(|f| f.read(cx).is_composing()) {
            return;
        }
        let typing = editing.is_some();
        let shell = self.shell.focus_handle(cx).is_focused(w);
        let query = self.query.focus_handle(cx).is_focused(w);
        if !matches!(self.page, Page::None) {
            match key {
                "escape" => self.dismiss(w, cx),
                "space" if matches!(self.page, Page::Jobs) && !event.is_held => {
                    self.dispatch(Pause, w, cx)
                }
                "pause" | "break" if ctrl && matches!(self.page, Page::Jobs) => {
                    self.dispatch(Cancel, w, cx)
                }
                "f5" if matches!(self.page, Page::Recovery) => {
                    self.load_recovery(self.recovery.offset, cx);
                }
                "pageup" | "pagedown" if matches!(self.page, Page::Recovery) => {
                    let page = &self.recovery;
                    let next = if key == "pageup" {
                        page.offset.saturating_sub(page.page_size)
                    } else {
                        page.offset + page.page_size
                    };
                    if next != page.offset && next < page.total {
                        self.load_recovery(next, cx);
                    }
                }
                "enter" if matches!(self.page, Page::Recovery) && !event.is_held => {
                    self.restore_item(self.palette_index, w, cx);
                }
                "space" if matches!(self.page, Page::QuickLook) => self.dismiss(w, cx),
                "down" | "up" | "pagedown" | "pageup"
                    if matches!(self.page, Page::Palette | Page::Recovery) =>
                {
                    let n = if matches!(self.page, Page::Recovery) {
                        self.recovery.recoverable.len()
                    } else {
                        self.matches(cx).len()
                    };
                    if n > 0 {
                        let delta = match key {
                            "down" => 1,
                            "up" => -1,
                            "pageup" => -6,
                            _ => 6,
                        };
                        self.palette_index =
                            (self.palette_index as i32 + delta).rem_euclid(n as i32) as usize;
                        self.overlay_scroll.scroll_to_item(self.palette_index);
                        cx.notify();
                    }
                }
                "up" | "down" | "tab" if matches!(self.page, Page::Menu { .. }) => {
                    let n = self.menu_items().len();
                    if let Page::Menu { row, .. } = &mut self.page
                        && n > 0
                    {
                        *row = (*row
                            + if key == "up" || key == "tab" && shift {
                                n - 1
                            } else {
                                1
                            })
                            % n;
                        self.overlay_scroll.scroll_to_item(*row);
                        cx.notify();
                    }
                }
                "enter" | "space" if matches!(self.page, Page::Menu { .. }) => {
                    if let Page::Menu { row, .. } = self.page
                        && !event.is_held
                        && let Some(&cmd) = self.menu_items().get(row)
                    {
                        self.dispatch(cmd, w, cx);
                    }
                }
                "enter" if event.is_held => (),
                "tab" if matches!(self.page, Page::Palette) => (),
                _ => return,
            }
        } else if key == "escape" {
            if query {
                self.query
                    .update(cx, |input, cx| input.set_value("", w, cx));
                self.dismiss(w, cx);
            } else if self.address_edit || typing {
                self.dismiss(w, cx);
            } else if self.notice.dismissible() {
                self.notice.clear();
            } else if self.console_open {
                self.console_open = false;
            } else if self.allowed(Clear) {
                self.dispatch(Clear, w, cx);
            } else if self.pane().route.search.is_some() {
                self.navigate(Travel::EndSearch, w, cx);
            } else if self.pane().loading.is_some() {
                self.stop_loading();
            }
            cx.notify();
        } else if shell && !ctrl && !alt && matches!(key, "up" | "down" | "tab") {
            if key == "tab" {
                self.complete(shift, w, cx);
            } else {
                self.history_move(key == "up", w, cx);
            }
        } else if ctrl && key == "tab" {
            let count = self.tabs.len();
            self.switch(
                (self.active + if shift { count - 1 } else { 1 }) % count,
                w,
                cx,
            );
        } else if let Some(cmd) = shortcut(key, ctrl, shift, alt, typing) {
            if !event.is_held || matches!(cmd, Back | Forward | Up) {
                if cmd == Console && shell && self.console_open {
                    self.console_open = false;
                    self.dismiss(w, cx);
                } else {
                    self.dispatch(cmd, w, cx);
                }
            }
        } else if !self.focus.is_focused(w) || typing || ctrl || alt {
            return;
        } else {
            let pane = self.pane();
            let current = pane.listing.position();
            let n = pane.listing.visible.len();
            let cols = pane.columns;
            if n == 0 {
                return;
            }
            let next = match key {
                "home" => 0,
                "end" => n - 1,
                "up" => current.map_or(n - 1, |i| i.saturating_sub(cols)),
                "down" => current.map_or(0, |i| (i + cols).min(n - 1)),
                "left" => current.unwrap_or(0).saturating_sub(1),
                "right" => current.map_or(0, |i| (i + 1).min(n - 1)),
                "pageup" => current.unwrap_or(0).saturating_sub(8 * cols),
                "pagedown" => current.map_or(0, |i| (i + 8 * cols).min(n - 1)),
                _ => return,
            };
            self.select(
                pane.id,
                pane.listing.visible[next],
                ws::Pick {
                    toggle: false,
                    extend: shift,
                },
                w,
                cx,
            );
            self.pane().show_cursor();
        }
        cx.stop_propagation();
        w.prevent_default();
    }
}

fn shortcut(key: &str, ctrl: bool, shift: bool, alt: bool, typing: bool) -> Option<Cmd> {
    let cmd = if ctrl && alt {
        match key {
            "n" => NewFile,
            _ => return None,
        }
    } else if ctrl && shift {
        match key {
            "p" => Palette,
            "r" => Recovery,
            "f" => Search,
            "n" => NewFolder,
            "c" if !typing => CopyPath,
            "m" => MoveTo,
            "y" => CopyTo,
            "z" if !typing => Redo,
            _ => return None,
        }
    } else if ctrl {
        match key {
            "l" => Address,
            "f" => Filter,
            "k" => Palette,
            "`" => Console,
            "," => Settings,
            "t" => NewTab,
            "w" => CloseTab,
            "n" => NewWindow,
            "b" => Sidebar,
            "j" => Tasks,
            "g" => SelectLocation,
            "f6" => NextPane,
            "d" => Favorite,
            "h" => Hidden,
            "o" => OpenFolder,
            "1" => List,
            "2" => Grid,
            "break" | "pause" => Cancel,
            _ if typing => return None,
            "v" => Paste,
            "x" => Cut,
            "c" => Copy,
            "a" => SelectAll,
            "i" => Invert,
            "z" => Undo,
            "y" => Redo,
            "enter" => OpenInTab,
            _ => return None,
        }
    } else if alt {
        match key {
            "left" => Back,
            "right" => Forward,
            "up" => Up,
            "d" => Address,
            "p" => Inspector,
            "enter" if !typing => Properties,
            _ => return None,
        }
    } else {
        match key {
            "f1" => Help,
            "f5" => Refresh,
            "f6" => Split,
            _ if typing => return None,
            "f2" => Rename,
            "enter" => Open,
            "backspace" => Up,
            "space" => QuickLook,
            "delete" if shift => Delete,
            "delete" => Trash,
            _ => return None,
        }
    };
    Some(cmd)
}

#[cfg(test)]
mod tests {
    use super::{Cmd, shortcut};
    #[test]
    fn input_editing_keeps_text_shortcuts() {
        for key in ["a", "c", "x", "v", "z", "y"] {
            assert_eq!(shortcut(key, true, false, false, true), None);
        }
        for key in ["space", "enter", "backspace", "delete"] {
            assert_eq!(shortcut(key, false, false, false, true), None);
        }
        assert_eq!(
            shortcut("delete", false, true, false, false),
            Some(Cmd::Delete)
        );
        assert_eq!(
            shortcut("delete", false, false, false, false),
            Some(Cmd::Trash)
        );
    }
}
