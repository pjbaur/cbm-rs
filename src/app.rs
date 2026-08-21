use crate::stats::Interface;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortMode {
    Name,
    Total,
    Receive,
}

impl SortMode {
    pub fn next(self) -> Self {
        match self {
            SortMode::Name => SortMode::Total,
            SortMode::Total => SortMode::Receive,
            SortMode::Receive => SortMode::Name,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SortMode::Name => "Name",
            SortMode::Total => "Total",
            SortMode::Receive => "Receive",
        }
    }
}

/// Everything mutable the UI needs between ticks, plus key handling.
pub struct App {
    pub bit_mode: bool,
    pub interval_ms: u64,
    pub selected: Option<String>,
    pub sort: SortMode,
    pub hide_idle: bool,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    pub fn new() -> Self {
        Self {
            bit_mode: false,
            interval_ms: 1000,
            selected: None,
            sort: SortMode::Name,
            hide_idle: false,
        }
    }

    /// Handle one key press. Returns false when the program should
    /// quit. `visible` is the current display-ordered interface list.
    pub fn handle_key(&mut self, key: KeyEvent, visible: &[&Interface]) -> bool {
        if key.kind != KeyEventKind::Press {
            return true;
        }
        match key.code {
            KeyCode::Char('q') => return false,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => return false,
            KeyCode::Char('b') => self.bit_mode = !self.bit_mode,
            KeyCode::Char('+') => self.interval_ms += 100,
            KeyCode::Char('-') => self.interval_ms = self.interval_ms.saturating_sub(100).max(100),
            KeyCode::Char('s') => self.sort = self.sort.next(),
            KeyCode::Char('i') => self.hide_idle = !self.hide_idle,
            KeyCode::Up | KeyCode::Char('p') => self.move_selection(visible, -1),
            KeyCode::Down | KeyCode::Char('n') => self.move_selection(visible, 1),
            _ => {}
        }
        true
    }

    /// Interfaces to render: hide-idle filter, then sort order.
    pub fn visible_interfaces<'a>(&self, interfaces: &'a [Interface]) -> Vec<&'a Interface> {
        let mut visible: Vec<&Interface> = if self.hide_idle {
            interfaces
                .iter()
                .filter(|i| i.lifetime_bytes() > 0)
                .collect()
        } else {
            interfaces.iter().collect()
        };
        match self.sort {
            SortMode::Name => {} // first-seen order, like the C version
            SortMode::Total => visible.sort_by(|a, b| b.total_speed().total_cmp(&a.total_speed())),
            SortMode::Receive => {
                visible.sort_by(|a, b| b.receive_speed().total_cmp(&a.receive_speed()))
            }
        }
        visible
    }

    fn move_selection(&mut self, visible: &[&Interface], delta: isize) {
        if visible.is_empty() {
            self.selected = None;
            return;
        }
        let next = if self.selected.is_none() {
            // No selection yet: first navigation selects the first item
            0
        } else {
            // Have selection: find current position, handle missing gracefully
            let current = self
                .selected
                .as_ref()
                .and_then(|n| visible.iter().position(|i| i.name() == n))
                .map_or(0, |i| i as isize);
            (current + delta).clamp(0, visible.len() as isize - 1) as usize
        };
        self.selected = Some(visible[next].name().to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::{Interface, Statistics};
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};
    use std::time::Duration;

    fn iface_at(name: &str, rx: u64, tx: u64) -> Interface {
        // Two samples 1s apart: counters go from half to full, so
        // receive_speed() == rx/2 and transmit_speed() == tx/2.
        let mut i = Interface::new(name);
        i.update(&Statistics {
            timestamp: Duration::from_secs(0),
            rx_bytes: rx / 2,
            tx_bytes: tx / 2,
            ..Default::default()
        });
        i.update(&Statistics {
            timestamp: Duration::from_secs(1),
            rx_bytes: rx,
            tx_bytes: tx,
            ..Default::default()
        });
        i
    }

    fn key(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: mods,
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        }
    }

    #[test]
    fn quit_keys() {
        let mut app = App::new();
        assert!(!app.handle_key(key(KeyCode::Char('q'), KeyModifiers::NONE), &[]));
        assert!(!app.handle_key(key(KeyCode::Char('c'), KeyModifiers::CONTROL), &[]));
    }

    #[test]
    fn interval_keys_clamp_at_100() {
        let mut app = App::new();
        app.interval_ms = 250;
        app.handle_key(key(KeyCode::Char('-'), KeyModifiers::NONE), &[]);
        assert_eq!(app.interval_ms, 150);
        app.handle_key(key(KeyCode::Char('-'), KeyModifiers::NONE), &[]);
        app.handle_key(key(KeyCode::Char('-'), KeyModifiers::NONE), &[]);
        assert_eq!(app.interval_ms, 100);
        app.handle_key(key(KeyCode::Char('+'), KeyModifiers::NONE), &[]);
        assert_eq!(app.interval_ms, 200);
    }

    #[test]
    fn toggles_flip() {
        let mut app = App::new();
        assert!(!app.bit_mode);
        app.handle_key(key(KeyCode::Char('b'), KeyModifiers::NONE), &[]);
        assert!(app.bit_mode);
        assert!(!app.hide_idle);
        app.handle_key(key(KeyCode::Char('i'), KeyModifiers::NONE), &[]);
        assert!(app.hide_idle);
        app.handle_key(key(KeyCode::Char('s'), KeyModifiers::NONE), &[]);
        assert!(matches!(app.sort, SortMode::Total));
        app.handle_key(key(KeyCode::Char('s'), KeyModifiers::NONE), &[]);
        assert!(matches!(app.sort, SortMode::Receive));
        app.handle_key(key(KeyCode::Char('s'), KeyModifiers::NONE), &[]);
        assert!(matches!(app.sort, SortMode::Name));
    }

    #[test]
    fn hide_idle_filters_zero_lifetime() {
        let app = App::new();
        let ifaces = vec![iface_at("lo", 0, 0), iface_at("en0", 1000, 2000)];
        let visible = app.visible_interfaces(&ifaces);
        assert_eq!(visible.len(), 2);
        let mut app2 = App::new();
        app2.hide_idle = true;
        let visible2 = app2.visible_interfaces(&ifaces);
        assert_eq!(visible2.len(), 1);
        assert_eq!(visible2[0].name(), "en0");
    }

    #[test]
    fn sorting_orders_descending_and_is_stable() {
        let ifaces = vec![
            iface_at("a", 100, 0),
            iface_at("b", 500, 0),
            iface_at("c", 500, 0),
        ];
        let mut app = App::new();
        app.sort = SortMode::Total;
        let v = app.visible_interfaces(&ifaces);
        assert_eq!(
            v.iter().map(|i| i.name()).collect::<Vec<_>>(),
            ["b", "c", "a"]
        );
        app.sort = SortMode::Receive;
        let v = app.visible_interfaces(&ifaces);
        assert_eq!(
            v.iter().map(|i| i.name()).collect::<Vec<_>>(),
            ["b", "c", "a"]
        );
    }

    #[test]
    fn selection_follows_name_and_clamps() {
        let ifaces = vec![
            iface_at("eth0", 1, 1),
            iface_at("eth1", 1, 1),
            iface_at("eth2", 1, 1),
        ];
        let mut app = App::new();
        let visible = app.visible_interfaces(&ifaces);
        app.handle_key(key(KeyCode::Down, KeyModifiers::NONE), &visible);
        assert_eq!(app.selected.as_deref(), Some("eth0"));
        app.handle_key(key(KeyCode::Down, KeyModifiers::NONE), &visible);
        assert_eq!(app.selected.as_deref(), Some("eth1"));
        app.handle_key(key(KeyCode::Up, KeyModifiers::NONE), &visible);
        assert_eq!(app.selected.as_deref(), Some("eth0"));
        app.handle_key(key(KeyCode::Up, KeyModifiers::NONE), &visible);
        assert_eq!(app.selected.as_deref(), Some("eth0"));
        app.handle_key(key(KeyCode::Down, KeyModifiers::NONE), &visible);
        app.handle_key(key(KeyCode::Down, KeyModifiers::NONE), &visible);
        app.handle_key(key(KeyCode::Down, KeyModifiers::NONE), &visible);
        assert_eq!(app.selected.as_deref(), Some("eth2"));
        // p/n aliases
        app.handle_key(key(KeyCode::Char('p'), KeyModifiers::NONE), &visible);
        assert_eq!(app.selected.as_deref(), Some("eth1"));
        app.handle_key(key(KeyCode::Char('n'), KeyModifiers::NONE), &visible);
        assert_eq!(app.selected.as_deref(), Some("eth2"));
    }

    #[test]
    fn selection_panic_when_selected_leaves_visible_list() {
        let ifaces = vec![iface_at("eth0", 1, 1), iface_at("eth1", 1, 1)];
        let mut app = App::new();
        let visible = app.visible_interfaces(&ifaces);
        // Select eth0
        app.handle_key(key(KeyCode::Down, KeyModifiers::NONE), &visible);
        assert_eq!(app.selected.as_deref(), Some("eth0"));

        // Enable hide_idle - both interfaces have traffic, so still visible
        app.hide_idle = true;
        let visible2 = app.visible_interfaces(&ifaces);
        app.handle_key(key(KeyCode::Down, KeyModifiers::NONE), &visible2);
        assert_eq!(app.selected.as_deref(), Some("eth1"));

        // Now test with an idle interface that gets filtered out
        let ifaces2 = vec![
            iface_at("lo", 0, 0),         // idle interface
            iface_at("eth0", 1000, 2000), // active interface
        ];
        let mut app2 = App::new();
        let visible3 = app2.visible_interfaces(&ifaces2);
        // Select the first interface (lo)
        app2.handle_key(key(KeyCode::Down, KeyModifiers::NONE), &visible3);
        assert_eq!(app2.selected.as_deref(), Some("lo"));

        // Enable hide_idle - lo is now filtered out
        app2.hide_idle = true;
        let visible4 = app2.visible_interfaces(&ifaces2);
        // This must not panic and should select the first visible interface (eth0)
        app2.handle_key(key(KeyCode::Down, KeyModifiers::NONE), &visible4);
        assert_eq!(app2.selected.as_deref(), Some("eth0"));
    }

    #[test]
    fn release_event_ignored() {
        let mut app = App::new();
        let ifaces = vec![iface_at("eth0", 1, 1)];
        let visible = app.visible_interfaces(&ifaces);

        // KeyEventKind::Release should return true and change nothing
        let release_key = KeyEvent {
            code: KeyCode::Char('q'),
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Release,
            state: KeyEventState::empty(),
        };
        assert!(app.handle_key(release_key, &visible)); // returns true (continue)
        assert!(app.selected.is_none()); // no state change
    }
}
