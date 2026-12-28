//! Private bindings to the pinned Windows x64 MediaPipe Tasks C ABI.
//! All inference is synchronous. Nothing borrowed from a result escapes detect.
use super::{Face, Object, Scene};
use image::RgbImage;
use libloading::Library;
use std::{
    ffi::{CStr, c_char, c_void},
    fs,
    io::Write,
    os::windows::fs::OpenOptionsExt,
    path::Path,
    ptr::{null, null_mut},
};

type Handle = *mut c_void;
type Error = *mut *mut c_char;
#[repr(C)]
struct Base {
    bytes: *const u8,
    len: u32,
    path: *const c_char,
    delegate: i32,
}
impl Base {
    fn new(model: &'static [u8]) -> Self {
        Self {
            bytes: model.as_ptr(),
            len: model.len() as u32,
            path: null(),
            delegate: 0,
        }
    }
}
#[repr(C)]
struct FaceOptions {
    base: Base,
    mode: i32,
    count: i32,
    detection: f32,
    presence: f32,
    tracking: f32,
    shapes: bool,
    matrices: bool,
    callback: Handle,
}
#[repr(C)]
struct ObjectOptions {
    base: Base,
    mode: i32,
    locale: *const c_char,
    count: i32,
    threshold: f32,
    allow: Handle,
    n_allow: i32,
    deny: Handle,
    n_deny: i32,
    callback: Handle,
}
#[repr(C)]
struct Category {
    index: i32,
    score: f32,
    name: *const c_char,
    display: *const c_char,
}
impl Category {
    fn label(&self) -> &str {
        if self.name.is_null() {
            return "";
        }
        unsafe { CStr::from_ptr(self.name) }.to_str().unwrap_or("")
    }
}
#[repr(C)]
struct Point {
    x: f32,
    y: f32,
    z: f32,
    has_visibility: u8,
    visibility: f32,
    has_presence: u8,
    presence: f32,
    name: *const c_char,
}
#[repr(C)]
struct List<T> {
    ptr: *const T,
    len: u32,
}
impl<T> List<T> {
    fn items(&self) -> &[T] {
        if self.ptr.is_null() {
            return &[];
        }
        // MediaPipe owns this array until the corresponding CloseResult.
        unsafe { std::slice::from_raw_parts(self.ptr, self.len as usize) }
    }
}
#[repr(C)]
struct Faces {
    points: List<List<Point>>,
    shapes: List<List<Category>>,
    matrices: List<c_void>,
}
#[repr(C)]
struct Detection {
    categories: *const Category,
    count: u32,
    left: i32,
    top: i32,
    bottom: i32,
    right: i32,
    keypoints: List<c_void>,
}

type Create<T> = unsafe extern "C" fn(*const T, *mut Handle, Error) -> i32;
type Detect<T> = unsafe extern "C" fn(Handle, Handle, Handle, *mut T, Error) -> i32;
type Close = unsafe extern "C" fn(Handle, Error) -> i32;
type Release<T> = unsafe extern "C" fn(*mut T);
type ImageCreate = unsafe extern "C" fn(i32, i32, i32, *const u8, i32, *mut Handle, Error) -> i32;
struct Api {
    image: ImageCreate,
    free: Release<c_void>,
    error: Release<c_char>,
    faces: Detect<Faces>,
    objects: Detect<List<Detection>>,
    free_faces: Release<Faces>,
    free_objects: Release<List<Detection>>,
    close_faces: Close,
    close_objects: Close,
    _library: Library,
}
pub struct Engine {
    api: Api,
    face: Handle,
    object: Handle,
}
// CPU image-mode calls have no thread affinity. The caller serializes access with a mutex.
unsafe impl Send for Engine {}

fn library(store: &Path) -> Result<Library, String> {
    const DLL: &[u8] = include_bytes!("../../models/libmediapipe.dll");
    let path = store
        .canonicalize()
        .map_err(|e| e.to_string())?
        .join("mediapipe-0.10.32.dll");
    // The operation store has a single writer. A failed first run must
    // never leave a partial library at the final path.
    if !path.exists() {
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut f = fs::File::create_new(&temp).map_err(|e| e.to_string())?;
        let write = f.write_all(DLL).and_then(|_| f.sync_all());
        drop(f);
        if let Err(e) = write.and_then(|_| fs::rename(&temp, &path)) {
            let _ = fs::remove_file(temp);
            return Err(e.to_string());
        }
    }
    // Hold a read-only sharing lock through verification and loading.
    let mut file = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)
        .map_err(|e| e.to_string())?;
    let mut hash = blake3::Hasher::new();
    std::io::copy(&mut file, &mut hash).map_err(|e| e.to_string())?;
    if hash.finalize() != blake3::hash(DLL) {
        return Err("Invalid local MediaPipe runtime".into());
    }
    unsafe { Library::new(path) }.map_err(|e| e.to_string())
}
impl Api {
    fn check(&self, status: i32, msg: *mut c_char) -> Result<(), String> {
        if status == 0 {
            return Ok(());
        }
        let mut detail = format!("MediaPipe status {status}");
        if !msg.is_null() {
            unsafe {
                detail = CStr::from_ptr(msg).to_string_lossy().into_owned();
                (self.error)(msg)
            }
        }
        Err(detail)
    }
}
impl Engine {
    pub fn new(store: &Path) -> Result<Self, String> {
        let lib = library(store)?;
        macro_rules! symbol {
            ($name:literal) => {
                unsafe { *lib.get($name.as_bytes()).map_err(|e| e.to_string())? }
            };
        }
        let create_face: Create<FaceOptions> = symbol!("MpFaceLandmarkerCreate");
        let create_object: Create<ObjectOptions> = symbol!("MpObjectDetectorCreate");
        let api = Api {
            image: symbol!("MpImageCreateFromUint8Data"),
            free: symbol!("MpImageFree"),
            error: symbol!("MpErrorFree"),
            faces: symbol!("MpFaceLandmarkerDetectImage"),
            objects: symbol!("MpObjectDetectorDetectImage"),
            free_faces: symbol!("MpFaceLandmarkerCloseResult"),
            free_objects: symbol!("MpObjectDetectorCloseResult"),
            close_faces: symbol!("MpFaceLandmarkerClose"),
            close_objects: symbol!("MpObjectDetectorClose"),
            _library: lib,
        };
        let mut engine = Self {
            api,
            face: null_mut(),
            object: null_mut(),
        };
        let mut msg = null_mut();
        let face = FaceOptions {
            base: Base::new(include_bytes!("../../models/face.task")),
            mode: 1,
            count: 8,
            detection: 0.55,
            presence: 0.6,
            tracking: 0.5,
            shapes: true,
            matrices: false,
            callback: null_mut(),
        };
        let object = ObjectOptions {
            base: Base::new(include_bytes!("../../models/objects.tflite")),
            mode: 1,
            locale: c"en".as_ptr(),
            count: 8,
            threshold: 0.5,
            allow: null_mut(),
            n_allow: 0,
            deny: null_mut(),
            n_deny: 0,
            callback: null_mut(),
        };
        unsafe {
            engine
                .api
                .check(create_face(&face, &mut engine.face, &mut msg), msg)?;
            engine
                .api
                .check(create_object(&object, &mut engine.object, &mut msg), msg)?;
        }
        Ok(engine)
    }
    pub fn detect(&mut self, img: &RgbImage) -> Result<Scene, String> {
        let api = &self.api;
        let (w, h) = (img.width() as i32, img.height() as i32);
        let mut image = null_mut();
        let mut msg = null_mut();
        let mut scene = Scene::default();
        unsafe {
            api.check(
                (api.image)(
                    1,
                    w,
                    h,
                    img.as_ptr(),
                    img.len() as i32,
                    &mut image,
                    &mut msg,
                ),
                msg,
            )?;
            let mut faces: Faces = std::mem::zeroed();
            let status = (api.faces)(self.face, image, null_mut(), &mut faces, &mut msg);
            if status != 0 {
                (api.free)(image);
                api.check(status, msg)?;
            }
            for (points, shapes) in faces.points.items().iter().zip(faces.shapes.items()) {
                let points = points.items();
                if points.len() < 468 {
                    continue;
                }
                let xy = |i: usize| (points[i].x * w as f32, points[i].y * h as f32);
                let score = |name: &str| {
                    shapes
                        .items()
                        .iter()
                        .find(|c| c.label() == name)
                        .map_or(0., |c| c.score)
                };
                scene.faces.push(Face {
                    eyes: [[xy(33), xy(133)], [xy(362), xy(263)]],
                    blink: [score("eyeBlinkLeft"), score("eyeBlinkRight")],
                    smile: (score("mouthSmileLeft") + score("mouthSmileRight")) * 0.5,
                    jaw: score("jawOpen"),
                    brow: score("browInnerUp"),
                });
            }
            (api.free_faces)(&mut faces);
            let mut objects: List<Detection> = std::mem::zeroed();
            let status = (api.objects)(self.object, image, null_mut(), &mut objects, &mut msg);
            (api.free)(image);
            api.check(status, msg)?;
            for d in objects.items() {
                if d.count == 0 || d.categories.is_null() {
                    continue;
                }
                let class = &*d.categories;
                scene.objects.push(Object {
                    name: class.label().into(),
                    score: class.score,
                    rect: [d.left as f32, d.top as f32, d.right as f32, d.bottom as f32],
                });
            }
            (api.free_objects)(&mut objects);
        }
        Ok(scene)
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        for (handle, close) in [
            (self.face, self.api.close_faces),
            (self.object, self.api.close_objects),
        ] {
            if !handle.is_null() {
                let mut msg = null_mut();
                unsafe {
                    let _ = self.api.check(close(handle, &mut msg), msg);
                }
            }
        }
    }
}
