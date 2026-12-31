// The light build has no Find files bar. App's queue names its messages all the same (nothing sends them here), so its
// methods stand for the full build's (app.rs) and do nothing. find_key is the full build's: a bookmarks ring's Search has it
// too.
use std::path::Path;

use serde_json::Value;
use slint::{Rgba8Pixel, SharedPixelBuffer};

use crate::{
    app::{App, Pick},
    core::{files::preview::Look, BarId},
};

impl App {
    pub fn find_open(&mut self, _v: &Value) {}

    pub fn find_reply(&mut self, _v: &Value) {}

    pub fn find_rank(&mut self, _v: &Value) {}

    pub fn find_more(&mut self, _v: &Value) {}

    pub fn find_meaning(&mut self, _v: &Value) {}

    pub fn find_do(&mut self, _i: i32, _gen: i32, _pick: Pick) {}

    pub fn find_icon(&mut self, _gen: i32, _path: &Path, _pixels: SharedPixelBuffer<Rgba8Pixel>, _thumb: bool) {}

    pub fn find_preview(&mut self, _bar: BarId, _seq: u64, _look: Look) {}

    pub fn find_peek(&mut self) {}

    pub fn peek_update(&mut self) {}

    pub fn peek_close(&mut self) {}

    pub fn find_clear(&self) {}

    pub fn find_move(&mut self, _key: &str) {}

    pub fn find_acts(&mut self, _row: i32, _gen: i32) {}

    pub fn acts_close(&mut self) {}

    pub fn acts_run(&mut self, _i: i32) {}

    pub fn find_rename(&mut self) {}

    pub fn rename_done(&mut self, _name: String) {}

    pub fn rename_cancel(&mut self) {}

    pub fn find_restore(&mut self) {}

    pub fn row_act(&mut self, _v: &Value) {}

    pub fn find_tick(&mut self) {}
}
