//! The scene where there is none: another system, or a build without the `scene` feature.

use std::sync::Arc;

use super::table::Table;
use super::{Drawn, Set};

pub enum Engine {}

impl Engine {
    pub fn start(_wake: impl Fn() + Send + 'static) -> Option<Self> {
        None
    }

    pub fn want(&self, _set: &Arc<Set>, _table: Table, _playing: bool, _still: bool) {
        match *self {}
    }

    pub fn take(&self) -> Drawn {
        match *self {}
    }

    pub fn failed(&self) -> bool {
        match *self {}
    }
}
