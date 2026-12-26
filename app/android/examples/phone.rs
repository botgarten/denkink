//! The app for the phone in a window as large as one. The mouse is a finger. `phone [FOLDER]`: where its drawings are,
//! by default one that the system clears some day.

fn main() {
    let own = std::env::args().nth(1).filter(|a| !a.starts_with('-'));
    let folder = own.map_or_else(|| std::env::temp_dir().join("denkink-phone"), Into::into);
    denkink_android::run(folder);
}
