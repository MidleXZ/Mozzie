#![forbid(unsafe_code)]

fn main() -> mozzie_native::NativeResult<()> {
    let mut session = mozzie_core::journal::Journal::open()?;
    let version = mozzie_native::bridge_version()?;
    println!("{} native bridge v{version}", mozzie_core::APP_NAME);
    session.restore_all()
}
