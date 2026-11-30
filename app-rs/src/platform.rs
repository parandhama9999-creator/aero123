//! What only the phone can do: share sheet, clipboard, orientation, speech, file picker, camera, Keystore, MP4.
//! On Android these call the small Java glue (AeroActivity) through JNI; on the desktop they do nothing or say so.

use aerofast_engine::heading::HeadingPlan;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// What an activity result brought back.
pub enum Outcome {
    Cancelled(Option<String>),
    Text(String),
    File { name: String, mime: String, bytes: Vec<u8> },
}

type Handler = Box<dyn FnOnce(Outcome)>;

thread_local! {
    static PENDING: RefCell<(i32, HashMap<i32, Handler>)> = RefCell::new((0, HashMap::new()));
}

/// Keeps the handler for a request; returns its id.
fn register(h: Handler) -> i32 {
    PENDING.with(|p| {
        let mut p = p.borrow_mut();
        p.0 += 1;
        let id = p.0;
        p.1.insert(id, h);
        id
    })
}

/// Runs the handler for a finished request (on the UI thread).
pub fn deliver(request: i32, outcome: Outcome) {
    if let Some(h) = PENDING.with(|p| p.borrow_mut().1.remove(&request)) {
        h(outcome);
    }
}

pub const MP4_WIDTH: u32 = 720;
pub const MP4_HEIGHT: u32 = 960;
pub const MP4_FPS: u32 = 24;

/// BT.601 limited-range planes of a straight RGBA frame; chroma from the top-left pixel of each 2 × 2 block.
pub fn rgba_to_yuv420(rgba: &[u8], w: usize, h: usize) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let mut y = vec![0u8; w * h];
    let mut u = vec![0u8; (w / 2) * (h / 2)];
    let mut v = vec![0u8; (w / 2) * (h / 2)];
    for row in 0..h {
        for col in 0..w {
            let p = (row * w + col) * 4;
            let (r, g, b) = (rgba[p] as i32, rgba[p + 1] as i32, rgba[p + 2] as i32);
            y[row * w + col] = ((((66 * r + 129 * g + 25 * b + 128) >> 8) + 16).clamp(0, 255)) as u8;
            if row % 2 == 0 && col % 2 == 0 && row / 2 < h / 2 && col / 2 < w / 2 {
                let i = (row / 2) * (w / 2) + col / 2;
                u[i] = ((((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128).clamp(0, 255)) as u8;
                v[i] = ((((112 * r - 94 * g - 18 * b + 128) >> 8) + 128).clamp(0, 255)) as u8;
            }
        }
    }
    (y, u, v)
}

/// Frames in the video (the animation's duration at MP4_FPS).
pub fn mp4_frame_count(plan: &HeadingPlan) -> usize {
    (aerofast_engine::heading_animation::duration_sec(plan) * MP4_FPS as f64) as usize
}

/// Draws frame i of the heading video as straight RGBA.
pub fn mp4_frame(plan: &HeadingPlan, label: &str, i: usize) -> Vec<u8> {
    let mut cv = crate::draw::Canvas::new(MP4_WIDTH, MP4_HEIGHT);
    let fr = aerofast_engine::heading_animation::frame_at(plan, i as f64 / MP4_FPS as f64);
    crate::screens::media::draw_frame(&mut cv, plan, &fr, 30.0, label);
    cv.to_rgba()
}

#[cfg(not(target_os = "android"))]
mod imp {
    use super::*;
    pub fn set_landscape(_on: bool) {}
    pub fn copy_text(_label: &str, _text: &str) {}
    pub fn share_text(_subject: &str, _text: &str) {}
    pub fn share_files(_files: &[PathBuf], _mime: &str, _subject: &str) {}
    pub fn open_url(_url: &str) {}
    pub fn start_speech(_request: i32, _prompt: &str) -> bool {
        false
    }
    pub fn pick_file(request: i32, _mimes: &[&str]) {
        deliver(request, Outcome::Cancelled(Some("No file picker in the desktop build.".into())));
    }
    pub fn take_photo(request: i32) {
        deliver(request, Outcome::Cancelled(Some("No camera in the desktop build.".into())));
    }
    /// The desktop build is for development: the secret is kept as typed.
    pub fn encrypt(plain: &str) -> String {
        format!("plain:{plain}")
    }
    pub fn decrypt(stored: &str) -> String {
        stored.strip_prefix("plain:").unwrap_or("").to_string()
    }
    pub fn encode_mp4(_plan: &HeadingPlan, _label: &str, _out: &Path, _progress: &dyn Fn(f32)) -> Result<PathBuf, String> {
        Err("the video encoder is only in the Android app".into())
    }
    pub fn pdf_page_count(_path: &Path) -> usize {
        0
    }
    pub fn ocr_lines(_image: &[u8]) -> Result<Vec<String>, String> {
        Err("on-phone text reading is only in the Android app".into())
    }
    pub fn pdf_page_png(_path: &Path, _index: usize) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(target_os = "android")]
mod imp {
    use super::*;
    use jni::objects::{JByteArray, JClass, JObject, JString, JValue};
    use jni::sys::jint;
    use jni::{JNIEnv, JavaVM, NativeMethod};

    use std::sync::atomic::{AtomicPtr, Ordering};

    /// Global reference to AeroActivity. ndk-context holds the Application, which has none of the glue methods.
    static ACTIVITY: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

    fn with_activity<R>(f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<R>) -> Option<R> {
        let ctx = ndk_context::android_context();
        let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }.ok()?;
        let mut env = vm.attach_current_thread().ok()?;
        let raw = ACTIVITY.load(Ordering::Acquire);
        if raw.is_null() {
            return None;
        }
        let activity = unsafe { JObject::from_raw(raw.cast()) };
        let r = f(&mut env, &activity);
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
        // The activity reference belongs to android-activity: never delete it
        std::mem::forget(activity);
        r.ok()
    }

    fn s<'a>(env: &mut JNIEnv<'a>, v: &str) -> jni::errors::Result<JString<'a>> {
        env.new_string(v)
    }

    fn strings<'a>(env: &mut JNIEnv<'a>, v: &[&str]) -> jni::errors::Result<jni::objects::JObjectArray<'a>> {
        let arr = env.new_object_array(v.len() as i32, "java/lang/String", JObject::null())?;
        for (i, x) in v.iter().enumerate() {
            let js = env.new_string(x)?;
            env.set_object_array_element(&arr, i as i32, js)?;
        }
        Ok(arr)
    }

    pub fn set_landscape(on: bool) {
        with_activity(|env, a| env.call_method(a, "setLandscape", "(Z)V", &[JValue::Bool(on as u8)]).map(|_| ()));
    }
    pub fn copy_text(label: &str, text: &str) {
        with_activity(|env, a| {
            let (l, t) = (s(env, label)?, s(env, text)?);
            env.call_method(a, "copyText", "(Ljava/lang/String;Ljava/lang/String;)V", &[(&l).into(), (&t).into()]).map(|_| ())
        });
    }
    pub fn share_text(subject: &str, text: &str) {
        with_activity(|env, a| {
            let (l, t) = (s(env, subject)?, s(env, text)?);
            env.call_method(a, "shareText", "(Ljava/lang/String;Ljava/lang/String;)V", &[(&l).into(), (&t).into()]).map(|_| ())
        });
    }
    pub fn share_files(files: &[PathBuf], mime: &str, subject: &str) {
        let paths: Vec<String> = files.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let refs: Vec<&str> = paths.iter().map(|p| p.as_str()).collect();
        with_activity(|env, a| {
            let arr = strings(env, &refs)?;
            let (m, sub) = (s(env, mime)?, s(env, subject)?);
            env.call_method(a, "shareFiles", "([Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V", &[(&arr).into(), (&m).into(), (&sub).into()])
                .map(|_| ())
        });
    }
    pub fn open_url(url: &str) {
        with_activity(|env, a| {
            let u = s(env, url)?;
            env.call_method(a, "openUrl", "(Ljava/lang/String;)V", &[(&u).into()]).map(|_| ())
        });
    }
    pub fn start_speech(request: i32, prompt: &str) -> bool {
        with_activity(|env, a| {
            let p = s(env, prompt)?;
            env.call_method(a, "startSpeech", "(ILjava/lang/String;)Z", &[JValue::Int(request), (&p).into()])?.z()
        })
        .unwrap_or(false)
    }
    pub fn pick_file(request: i32, mimes: &[&str]) {
        with_activity(|env, a| {
            let arr = strings(env, mimes)?;
            env.call_method(a, "pickFile", "(I[Ljava/lang/String;)V", &[JValue::Int(request), (&arr).into()]).map(|_| ())
        });
    }
    pub fn take_photo(request: i32) {
        with_activity(|env, a| env.call_method(a, "takePhoto", "(I)V", &[JValue::Int(request)]).map(|_| ()));
    }
    fn string_call(name: &str, arg: &str) -> String {
        with_activity(|env, a| {
            let v = s(env, arg)?;
            let r = env.call_method(a, name, "(Ljava/lang/String;)Ljava/lang/String;", &[(&v).into()])?.l()?;
            let js = JString::from(r);
            let out: String = env.get_string(&js)?.into();
            Ok(out)
        })
        .unwrap_or_default()
    }
    pub fn encrypt(plain: &str) -> String {
        string_call("encrypt", plain)
    }
    pub fn decrypt(stored: &str) -> String {
        string_call("decrypt", stored)
    }

    pub fn encode_mp4(plan: &HeadingPlan, label: &str, out: &Path, progress: &dyn Fn(f32)) -> Result<PathBuf, String> {
        let frames = mp4_frame_count(plan);
        let res = with_activity(|env, a| -> jni::errors::Result<Result<(), String>> {
            let p = s(env, &out.to_string_lossy())?;
            let w = env.call_method(
                a,
                "newMp4Writer",
                "(Ljava/lang/String;IIII)Lcom/aistudio/aerofast/rust/Mp4Writer;",
                &[(&p).into(), JValue::Int(MP4_WIDTH as i32), JValue::Int(MP4_HEIGHT as i32), JValue::Int(MP4_FPS as i32), JValue::Int(3_000_000)],
            );
            let writer = match w.and_then(|v| v.l()) {
                Ok(o) => o,
                Err(_) => return Ok(Err("the phone's H.264 encoder could not be opened".into())),
            };
            for i in 0..frames {
                let rgba = mp4_frame(plan, label, i);
                let (y, u, v) = rgba_to_yuv420(&rgba, MP4_WIDTH as usize, MP4_HEIGHT as usize);
                let pts = i as i64 * 1_000_000 / MP4_FPS as i64;
                env.with_local_frame(8, |env| -> jni::errors::Result<()> {
                    let (jy, ju, jv) = (env.byte_array_from_slice(&y)?, env.byte_array_from_slice(&u)?, env.byte_array_from_slice(&v)?);
                    env.call_method(&writer, "frame", "([B[B[BJ)V", &[(&jy).into(), (&ju).into(), (&jv).into(), JValue::Long(pts)])?;
                    Ok(())
                })
                .ok();
                if env.exception_check().unwrap_or(false) {
                    let _ = env.exception_clear();
                    let _ = env.call_method(&writer, "release", "()V", &[]);
                    return Ok(Err("the encoder rejected a frame".into()));
                }
                progress((i + 1) as f32 / (frames + 1) as f32);
            }
            let pts = frames as i64 * 1_000_000 / MP4_FPS as i64;
            env.call_method(&writer, "finish", "(J)V", &[JValue::Long(pts)])?;
            Ok(Ok(()))
        });
        match res {
            Some(Ok(())) => Ok(out.to_path_buf()),
            Some(Err(e)) => Err(e),
            None => Err("the encoder stopped with an error".into()),
        }
    }

    pub fn pdf_page_count(path: &Path) -> usize {
        with_activity(|env, a| {
            let p = s(env, &path.to_string_lossy())?;
            env.call_method(a, "pdfPageCount", "(Ljava/lang/String;)I", &[(&p).into()])?.i()
        })
        .unwrap_or(0)
        .max(0) as usize
    }
    pub fn pdf_page_png(path: &Path, index: usize) -> Option<Vec<u8>> {
        with_activity(|env, a| {
            let p = s(env, &path.to_string_lossy())?;
            let o = env.call_method(a, "pdfPagePng", "(Ljava/lang/String;I)[B", &[(&p).into(), JValue::Int(index as i32)])?.l()?;
            if o.is_null() {
                return Ok(None);
            }
            let arr = JByteArray::from(o);
            Ok(Some(env.convert_byte_array(&arr)?))
        })
        .flatten()
    }

    pub fn ocr_lines(image: &[u8]) -> Result<Vec<String>, String> {
        let r = with_activity(|env, a| -> jni::errors::Result<Result<Vec<String>, String>> {
            let arr = env.byte_array_from_slice(image)?;
            let res = env.call_method(a, "ocrLines", "([B)[Ljava/lang/String;", &[(&arr).into()]);
            if env.exception_check()? {
                let ex = env.exception_occurred()?;
                env.exception_clear()?;
                let msg = env.call_method(&ex, "toString", "()Ljava/lang/String;", &[]).and_then(|m| m.l()).map(JString::from);
                let text: String = match msg {
                    Ok(js) => env.get_string(&js).map(|s| s.into()).unwrap_or_else(|_| "text recognition failed".into()),
                    Err(_) => "text recognition failed".into(),
                };
                return Ok(Err(text));
            }
            let obj = jni::objects::JObjectArray::from(res?.l()?);
            let n = env.get_array_length(&obj)?;
            let mut out = Vec::new();
            for i in 0..n {
                let js = JString::from(env.get_object_array_element(&obj, i)?);
                out.push(env.get_string(&js)?.into());
            }
            Ok(Ok(out))
        });
        r.unwrap_or_else(|| Err("text recognition failed".into()))
    }

    extern "system" fn on_result<'a>(mut env: JNIEnv<'a>, _c: JClass<'a>, request: jint, kind: jint, text: JString<'a>, mime: JString<'a>, data: JByteArray<'a>) {
        let get = |env: &mut JNIEnv, js: &JString| -> Option<String> {
            if js.is_null() {
                None
            } else {
                env.get_string(js).ok().map(|s| s.into())
            }
        };
        let t = get(&mut env, &text);
        let m = get(&mut env, &mime);
        let bytes = if data.is_null() { Vec::new() } else { env.convert_byte_array(&data).unwrap_or_default() };
        let outcome = match kind {
            1 => Outcome::Text(t.unwrap_or_default()),
            2 => Outcome::File { name: t.unwrap_or_default(), mime: m.unwrap_or_default(), bytes },
            _ => Outcome::Cancelled(t),
        };
        let _ = slint::invoke_from_event_loop(move || deliver(request, outcome));
    }

    /// Connects AeroActivity.onResult to Rust (the library is loaded by NativeActivity, not System.loadLibrary).
    pub fn init(activity: *mut std::ffi::c_void) {
        // Our own global reference, so the activity stays valid on every thread for the life of the app
        let ctx = ndk_context::android_context();
        if let Ok(vm) = unsafe { JavaVM::from_raw(ctx.vm().cast()) } {
            if let Ok(env) = vm.attach_current_thread() {
                let local = unsafe { JObject::from_raw(activity.cast()) };
                if let Ok(g) = env.new_global_ref(&local) {
                    ACTIVITY.store(g.as_obj().as_raw().cast(), Ordering::Release);
                    std::mem::forget(g);
                }
                std::mem::forget(local);
            }
        }
        with_activity(|env, a| {
            let class = env.get_object_class(a)?;
            env.register_native_methods(
                &class,
                &[NativeMethod {
                    name: "onResult".into(),
                    sig: "(IILjava/lang/String;Ljava/lang/String;[B)V".into(),
                    fn_ptr: on_result as *mut std::ffi::c_void,
                }],
            )
        });
    }
}

#[cfg(target_os = "android")]
pub use imp::init;
pub use imp::{copy_text, decrypt, encrypt, open_url, ocr_lines, pdf_page_count, pdf_page_png, set_landscape, share_files, share_text};

/// Voice dictation; the handler gets the text, or None if cancelled. Returns false when the phone has no recogniser.
pub fn speech(prompt: &str, done: impl FnOnce(Option<String>) + 'static) -> bool {
    let id = register(Box::new(move |o| {
        done(match o {
            Outcome::Text(t) => Some(t),
            _ => None,
        })
    }));
    let ok = imp::start_speech(id, prompt);
    if !ok {
        PENDING.with(|p| p.borrow_mut().1.remove(&id));
    }
    ok
}

/// System file picker for these MIME types.
pub fn pick_file(mimes: &[&str], done: impl FnOnce(Outcome) + 'static) {
    let id = register(Box::new(done));
    imp::pick_file(id, mimes);
}

/// Photo through the phone's camera app.
pub fn take_photo(done: impl FnOnce(Outcome) + 'static) {
    let id = register(Box::new(done));
    imp::take_photo(id);
}

/// Writes the heading video on a worker thread; progress and the result come back on the UI thread.
pub fn encode_heading_mp4(
    plan: HeadingPlan,
    label: String,
    out: PathBuf,
    progress: impl Fn(f32) + Send + Clone + 'static,
    done: impl FnOnce(Result<PathBuf, String>) + Send + 'static,
) {
    std::thread::spawn(move || {
        let p = progress.clone();
        let report = move |f: f32| {
            let p = p.clone();
            let _ = slint::invoke_from_event_loop(move || p(f));
        };
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| imp::encode_mp4(&plan, &label, &out, &report)))
            .unwrap_or_else(|_| Err("the encoder stopped with an error".into()));
        let _ = slint::invoke_from_event_loop(move || done(res));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yuv_matches_bt601() {
        // White, black, red pixels in a 2 × 2 frame (plus one more)
        let rgba = [255, 255, 255, 255, 0, 0, 0, 255, 255, 0, 0, 255, 0, 0, 255, 255];
        let (y, u, v) = rgba_to_yuv420(&rgba, 2, 2);
        assert_eq!(y, vec![235, 16, 82, 41]);
        assert_eq!((u[0], v[0]), (128, 128));
    }

    #[test]
    fn video_frames_render() {
        let r = crate::state::AppState::default().calculate();
        let plan = r.heading_plan.as_ref().unwrap();
        assert!(mp4_frame_count(plan) > 24);
        assert_eq!(mp4_frame(plan, "x", 30).len(), (MP4_WIDTH * MP4_HEIGHT * 4) as usize);
    }
}
