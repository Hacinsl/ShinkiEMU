//! Output-only SAF grant. The Kotlin side owns document creation and cleanup.
use super::android::call_activity;
use crate::browser_export::Conflict;
use jni::{
    jni_sig, jni_str,
    objects::{JString, JValue},
};
use std::{fs::File, io, os::fd::FromRawFd, path::Path};

pub(crate) fn write(
    root: &Path,
    game: &Path,
    relative: &str,
    policy: Conflict,
    stream: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<bool> {
    let policy = match policy {
        Conflict::Rename => 0,
        Conflict::Skip => 1,
        Conflict::Overwrite => 2,
    };
    let opened = call_activity("beginResourceExport", |env, activity| {
        let root = env.new_string(root.to_string_lossy().as_ref())?;
        let game = env.new_string(game.to_string_lossy().as_ref())?;
        let path = env.new_string(relative)?;
        let value = env
            .call_method(
                activity,
                jni_str!("beginResourceExport"),
                jni_sig!(
                    "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;I)Ljava/lang/String;"
                ),
                &[
                    JValue::Object(&root),
                    JValue::Object(&game),
                    JValue::Object(&path),
                    JValue::Int(policy),
                ],
            )?
            .l()?;
        env.cast_local::<JString>(value)?.try_to_string(env)
    })
    .map_err(io::Error::other)?;
    if opened.is_empty() {
        return Ok(false);
    }
    let (fd, ticket) = opened.split_once(':').ok_or(io::ErrorKind::InvalidData)?;
    let fd = fd
        .parse::<i32>()
        .ok()
        .filter(|n| *n >= 0)
        .ok_or(io::ErrorKind::InvalidData)?;
    // SAFETY: beginResourceExport calls detachFd(), transferring the descriptor once.
    let mut file = unsafe { File::from_raw_fd(fd) };
    let result = stream(&mut file);
    drop(file);
    call_activity("finishResourceExport", |env, activity| {
        let token = env.new_string(ticket)?;
        env.call_method(
            activity,
            jni_str!("finishResourceExport"),
            jni_sig!("(Ljava/lang/String;Z)V"),
            &[JValue::Object(&token), JValue::Bool(result.is_ok())],
        )?
        .v()
    })
    .map_err(io::Error::other)?;
    result.map(|_| true)
}
