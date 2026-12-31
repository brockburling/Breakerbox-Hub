//! The tray icon: Breakerbox's way back in while its window is shut.

use tray_icon::menu::{CheckMenuItem, Submenu, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use std::sync::mpsc::{self, Receiver};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrayAction {
    Open,
    Quit,
}

/// The menu's lines for profiles, the one in use, and the part of the menu they are in.
type Listed = (Vec<(MenuId, String)>, Option<String>, Option<Submenu>);

pub struct Tray {
    _icon: TrayIcon,
    /// What the icon and its menu were asked, handed over the moment it
    /// happens.
    menu: Receiver<MenuEvent>,
    clicks: Receiver<TrayIconEvent>,
    open: MenuId,
    quit: MenuId,
    menu_shown: Menu,
    /// The profiles as the menu lists them, with the one in use; and their part of the menu.
    listed: std::cell::RefCell<Listed>,
    /// What the icon last said when pointed at.
    said: std::cell::RefCell<String>,
}

impl Tray {
    /// `None` when the tray icon can't be made.
    pub fn new() -> Option<Tray> {
        let open = MenuItem::new("Open Breakerbox Hub", true, None);
        let quit = MenuItem::new("Quit", true, None);
        let shown = Menu::new();
        shown.append_items(&[&open, &PredefinedMenuItem::separator(), &quit]).ok()?;
        // The icon built into the program file (Windows picks the size
        // drawn for the tray); the logo picture if that isn't there.
        let icon = Icon::from_resource(1, None).ok().or_else(|| {
            let (rgba, width, height) = breakerbox_look::logo_rgba()?;
            Icon::from_rgba(rgba, width, height).ok()
        })?;
        let tray = TrayIconBuilder::new()
            .with_tooltip(breakerbox_core::NAME)
            .with_icon(icon)
            .with_menu(Box::new(shown.clone()))
            .with_menu_on_left_click(false)
            .build()
            .ok()?;
        // Windows tells the icon the moment it is used. Each use is kept
        // for `poll`, and whoever is listening on this thread is told at
        // once: nothing waits for the next look.
        let (menu_in, menu) = mpsc::channel();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event| {
            let _ = menu_in.send(event);
            crate::platform::beat_now();
        })));
        let (clicks_in, clicks) = mpsc::channel();
        TrayIconEvent::set_event_handler(Some(move |event| {
            let _ = clicks_in.send(event);
            crate::platform::beat_now();
        }));
        Some(Tray { _icon: tray, menu, clicks, open: open.id().clone(), quit: quit.id().clone(), menu_shown: shown, listed: Default::default(), said: std::cell::RefCell::new(breakerbox_core::NAME.to_string()) })
    }

    /// What the icon says when pointed at: the program's name, and
    /// under it whatever is over its temperature warning.
    pub fn say(&self, lines: &[String]) {
        let mut text = breakerbox_core::NAME.to_string();
        for line in lines {
            text.push('\n');
            text.push_str(line);
        }
        // Windows shows at most 127 characters.
        let text: String = text.chars().take(127).collect();
        if *self.said.borrow() != text {
            let _ = self._icon.set_tooltip(Some(&text));
            *self.said.borrow_mut() = text;
        }
    }

    /// Has the menu list these profiles, to switch from there.
    pub fn profiles(&self, profiles: &crate::profiles::Profiles) {
        let mut listed = self.listed.borrow_mut();
        let names: Vec<String> = profiles.all.iter().map(|profile| profile.name.clone()).collect();
        if listed.0.iter().map(|(_, name)| name).eq(&names) && listed.1 == profiles.active {
            return;
        }
        if let Some(old) = listed.2.take() {
            let _ = self.menu_shown.remove(&old);
        }
        listed.0.clear();
        listed.1 = profiles.active.clone();
        if names.is_empty() {
            return;
        }
        let part = Submenu::new("Profiles", true);
        for name in names {
            let item = CheckMenuItem::new(name.replace('&', "&&"), true, profiles.active.as_ref() == Some(&name), None);
            let _ = part.append(&item);
            listed.0.push((item.id().clone(), name));
        }
        let _ = self.menu_shown.insert(&part, 1);
        listed.2 = Some(part);
    }

    /// Takes the icon out of the tray now, for a quit that won't get to
    /// tidy up.
    /// Windows' number for the icon's own hidden window.
    pub fn window(&self) -> isize {
        #[cfg(windows)]
        return self._icon.window_handle() as isize;
        #[cfg(not(windows))]
        0
    }

    pub fn hide(&self) {
        let _ = self._icon.set_visible(false);
    }

    /// What the user asked of the tray icon since the last call, if anything.
    pub fn poll(&self) -> Option<TrayAction> {
        let mut action = None;
        while let Ok(event) = self.menu.try_recv() {
            if event.id == self.quit {
                return Some(TrayAction::Quit);
            }
            if event.id == self.open {
                action = Some(TrayAction::Open);
            }
            if let Some((_, name)) = self.listed.borrow().0.iter().find(|(id, _)| *id == event.id) {
                crate::profiles::ask(name);
            }
        }
        while let Ok(event) = self.clicks.try_recv() {
            match event {
                TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }
                | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => action = Some(TrayAction::Open),
                _ => {}
            }
        }
        action
    }
}
