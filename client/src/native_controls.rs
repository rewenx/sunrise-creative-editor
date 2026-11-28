use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering::Relaxed},
};

static PLACING: AtomicBool = AtomicBool::new(false);
static NIGHTVISION: AtomicBool = AtomicBool::new(false);
static KEYS: Mutex<Vec<(&'static str, u32)>> = Mutex::new(Vec::new());

pub fn set_placing(placing: bool) {
    PLACING.store(placing, Relaxed);
    if !placing {
        KEYS.lock().unwrap().clear();
    }
}

pub fn placing() -> bool {
    PLACING.load(Relaxed)
}

pub fn placement_key(key: &'static str, modifiers: u32) {
    let mut keys = KEYS.lock().unwrap();
    if keys.len() < 32 {
        keys.push((key, modifiers));
    }
}

pub fn take_placement_keys() -> Vec<(&'static str, u32)> {
    std::mem::take(&mut *KEYS.lock().unwrap())
}

pub fn set_nightvision(enabled: bool) {
    NIGHTVISION.store(enabled, Relaxed);
}

pub fn nightvision() -> bool {
    NIGHTVISION.load(Relaxed)
}
