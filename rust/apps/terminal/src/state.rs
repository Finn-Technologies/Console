//! Shared application state for the standalone FinnOS terminal.

use std::{cell::RefCell, path::PathBuf, rc::Rc};

use gtk::prelude::*;

use crate::{
    config::Config,
    system::CpuSampler,
    terminal::Pane,
    theme::{self, Scheme},
};

pub struct SearchUi {
    pub root: gtk::Box,
    pub entry: gtk::Entry,
    pub count: gtk::Label,
    pub case_btn: gtk::ToggleButton,
}

pub struct AppState {
    pub config: Config,
    pub start_dir: PathBuf,
    pub schemes: Vec<Scheme>,
    pub font_family: String,
    pub font_size: f64,
    pub tabs: Vec<Rc<RefCell<Pane>>>,
    pub active_id: u64,
    pub next_id: u64,
    pub split_left: Option<u64>,
    pub split_right: Option<u64>,
    pub broadcast: bool,
    pub css: gtk::CssProvider,
    pub window: gtk::Window,
    pub root_overlay: gtk::Overlay,
    pub main_row: gtk::Overlay,
    pub content_holder: gtk::Box,
    pub tabs_bar: gtk::Box,
    pub rail_box: gtk::Box,
    pub rail_list: gtk::Box,
    pub header: gtk::Box,
    pub status_bar: gtk::Box,
    pub status_left: gtk::Label,
    pub status_right: gtk::Label,
    pub cpu: CpuSampler,
    pub search_ui: Option<SearchUi>,
    pub modal_widgets: Vec<gtk::Widget>,
    pub editing_tab: Option<u64>,
    pub pending_paste: Option<(u64, String, usize)>,
    pub allow_close: bool,
    pub toast: Option<gtk::Widget>,
    pub toast_seq: u64,
    pub header_tabs_holder: gtk::Box,
    pub topbar_title: gtk::Label,
}

impl AppState {
    pub fn current_scheme(&self) -> Scheme {
        let idx = self.config.color_scheme.max(0) as usize;
        self.schemes
            .get(idx)
            .or_else(|| self.schemes.first())
            .cloned()
            .unwrap_or_else(|| theme::load_schemes().remove(0))
    }

    pub fn rain_active(&self) -> bool {
        self.config.hacker_rain && self.current_scheme().is_hacker()
    }

    pub fn tab_by_id(&self, id: u64) -> Option<Rc<RefCell<Pane>>> {
        self.tabs.iter().find(|t| t.borrow().id == id).cloned()
    }

    pub fn active_pane(&self) -> Option<Rc<RefCell<Pane>>> {
        self.tab_by_id(self.active_id)
    }

    pub fn split_partner_of(&self, id: u64) -> Option<u64> {
        if !self.broadcast {
            return None;
        }
        match (self.split_left, self.split_right) {
            (Some(l), Some(r)) if l == id => Some(r),
            (Some(l), Some(r)) if r == id => Some(l),
            _ => None,
        }
    }

    pub fn queue_draw_all(&self) {
        for tab in &self.tabs {
            tab.borrow().area.queue_draw();
        }
    }
}
