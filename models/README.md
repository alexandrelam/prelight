# Offline inference assets

The Windows x64 build embeds these unmodified files. The app does not fetch models. Keep the pinned runtime and the native bindings in sync.

| File | Source | SHA-256 |
| --- | --- | --- |
| libmediapipe.dll | [MediaPipe 0.10.32 Windows x64 wheel](https://pypi.org/project/mediapipe/0.10.32/#files), mediapipe/tasks/c | 6dbb21a391cf79bead3d82efb00d02b3638435340c950545042b83194a5b87e7 |
| face.task | [Google Face Landmarker, float16 v1](https://storage.googleapis.com/mediapipe-models/face_landmarker/face_landmarker/float16/1/face_landmarker.task) | 64184e229b263107bc2b804c6625db1341ff2bb731874b0bcc2fe6544e0bc9ff |
| objects.tflite | [Google EfficientDet Lite0, int8 v1](https://storage.googleapis.com/mediapipe-models/object_detector/efficientdet_lite0/int8/1/efficientdet_lite0.tflite) | 0720bf247bd76e6594ea28fa9c6f7c5242be774818997dbbeffc4da460c723bb |

MediaPipe runtime © The MediaPipe Authors. The wheel's [Apache 2.0 license](MediaPipe-LICENSE) is included here. See Google's [Face Landmarker](https://ai.google.dev/edge/mediapipe/solutions/vision/face_landmarker) and [Object Detector](https://ai.google.dev/edge/mediapipe/solutions/vision/object_detector) pages for model information.

The optional inference test uses the MediaPipe [portrait](https://storage.googleapis.com/mediapipe-assets/portrait.jpg) and [pets](https://storage.googleapis.com/mediapipe-assets/cats_and_dogs.jpg) fixtures at `target/portrait.jpg` and `target/pets.jpg`. Run `cargo test --release --locked model_examples -- --ignored --nocapture` from the repository root. Those images are excluded from the build.
