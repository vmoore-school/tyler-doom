//! The player's face for the status bar and death screens. Frames are grabbed on a thread so a
//! slow camera never stalls the game.

use std::sync::mpsc::{sync_channel, Receiver};

use nokhwa::pixel_format::RgbFormat;
use nokhwa::utils::{CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType};
use nokhwa::Camera;
use tylerdoom::Surface;

/// Start the first camera, if there is one. Without one this just never sends anything.
pub fn start() -> Receiver<Surface> {
    let (tx, rx) = sync_channel(1);
    std::thread::spawn(move || {
        let mut cam = match open() {
            Ok(cam) => cam,
            Err(e) => return eprintln!("webcam unavailable: {e}"),
        };
        while let Ok(frame) = cam.frame() {
            let Ok(img) = frame.decode_image::<RgbFormat>() else { continue };
            let (w, h) = (img.width() as i32, img.height() as i32);
            let side = w.min(h); // centre square, mirrored like a selfie
            let mut face = Surface::new(side, side);
            for (out, i) in face.px.iter_mut().zip(0..) {
                let (x, y) = ((w - side) / 2 + side - 1 - i % side, (h - side) / 2 + i / side);
                let [r, g, b] = img.get_pixel(x as u32, y as u32).0;
                *out = u32::from_be_bytes([255, r, g, b]);
            }
            if let Err(std::sync::mpsc::TrySendError::Disconnected(_)) = tx.try_send(face.smoothscaled(120, 120)) {
                return;
            }
        }
    });
    rx
}

fn open() -> Result<Camera, nokhwa::NokhwaError> {
    let any = RequestedFormat::new::<RgbFormat>(RequestedFormatType::None);
    let mut cam = Camera::new(CameraIndex::Index(0), any)?;
    // The smallest picture that's still big enough: it's shown at 120x120 at most.
    let formats = cam.compatible_camera_formats()?;
    let usable = formats.into_iter().filter(|f| {
        f.height() >= 120 && matches!(f.format(), FrameFormat::MJPEG | FrameFormat::YUYV | FrameFormat::NV12)
    });
    if let Some(best) = usable.min_by_key(|f| (f.width() * f.height(), f.frame_rate().abs_diff(30))) {
        cam.set_camera_requset(RequestedFormat::new::<RgbFormat>(RequestedFormatType::Exact(best)))?;
    }
    cam.open_stream()?;
    Ok(cam)
}
