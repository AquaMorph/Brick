# Checking point tracking on real footage

The ordinary tests run offline with `cargo test -p brick-track`. The ignored
`reference_tracks` test runs the drawing tracker's actual frame step on a
directory of local footage. It includes prediction, alignment to the frame
where the point was placed, handling a loss and looking for the point again.

## Data split

Keep the footage under `.tracking-data` at the repository root. It is ignored
by Git. Choose the split by scene before working on the tracker. Use only
`development` for tuning. Reserve `held-out` for comparing frozen builds.

| Source | Development | Held out |
| --- | --- | --- |
| [KITTI Flow 2015](https://www.cvlibs.net/datasets/kitti/eval_scene_flow.php?benchmark=flow) | Training scenes 000000–000159 | Training scenes 000160–000199 |
| [KITTI Flow 2012](https://www.cvlibs.net/datasets/kitti/eval_flow.php) | None | All 194 labeled pairs in `kitti12` |
| [TAP-Vid-DAVIS](https://github.com/google-deepmind/tapnet/tree/main/tapnet/tapvid) | All 30 videos, previously used to calibrate Brick | None |
| [RoboTAP](https://github.com/google-deepmind/tapnet#robotap) | None | All videos in splits 0 and 1, in `robotap` and `robotap1` |

The second comparison added KITTI 2012 and RoboTAP split 1 for a fresh
evaluation. Keep them separate from the original KITTI 2015 and RoboTAP
split 0 test sets when reporting results. No scene from any of these four
sets is for development.

### Preparing a new copy

From the repository root, pass each downloaded archive to the converter.
It needs Python 3.11 or newer, plus NumPy for the video datasets. The video
conversion verifies the published pickle before loading it and temporarily
needs about 7 GB of disk space in addition to the archives and output.

```sh
mkdir -p .tracking-data
curl -fL -o .tracking-data/data_scene_flow.zip https://s3.eu-central-1.amazonaws.com/avg-kitti/data_scene_flow.zip
python3 crates/brick-track/footage.py kitti .tracking-data/data_scene_flow.zip
curl -fL -o .tracking-data/data_stereo_flow.zip https://s3.eu-central-1.amazonaws.com/avg-kitti/data_stereo_flow.zip
python3 crates/brick-track/footage.py kitti12 .tracking-data/data_stereo_flow.zip
curl -fL -o .tracking-data/tapvid_davis.zip https://storage.googleapis.com/dm-tapnet/tapvid_davis.zip
python3 crates/brick-track/footage.py davis .tracking-data/tapvid_davis.zip
curl -fL -o .tracking-data/robotap.zip https://storage.googleapis.com/dm-tapnet/robotap/robotap.zip
python3 crates/brick-track/footage.py robotap .tracking-data/robotap.zip
python3 crates/brick-track/footage.py robotap1 .tracking-data/robotap.zip
```

The [KITTI benchmark](https://www.cvlibs.net/datasets/kitti/) supplies a
pair of color frames and a flow map for each scene. The test samples 64
evenly spaced entries in scan order from the valid, non-occluded flow map.
The video datasets supply manual point tracks and occlusion labels. The
converter orders videos by name and uniformly samples up to 32 frames
across each video and up to eight point IDs. It writes RGB frames at their
original size and normalized coordinates with missing positions marked
`nan`. See the source archives for credits and terms of use.

### Running a comparison

Set `BRICK_FOOTAGE` to the absolute path of one prepared dataset. For example,
to measure the development videos on Linux or macOS, run

```sh
BRICK_FOOTAGE="$PWD/.tracking-data/development/davis" \
  cargo test --release --locked -p brick-track reference_tracks -- --ignored --nocapture
```

Use identical inputs, compiler settings and hardware for both builds. Repeat
in reverse order when comparing time. The timer covers tracking one point
for one step, excluding decoding, building the image pyramids and reporting.

How the larger surfaces of the picture moved between two frames is worked
out for the first point that needs it and kept for the others, so its time
falls on one point of each pair. The mean over the many points of a KITTI
pair is therefore a little less than a single drawing in the app pays. To
time that, follow one track of each scene in a copy of the test. Only a point
that hardly moved before and is not found clearly needs it, and live view
never does.

Following a video from one point is a long chain, where one different
decision early on changes every step after it. Changes of 1 percent in the
total for the 30 development videos can be chance. Starting the same tracks
at more frames, forward and back, tells more.

The first visible sample of each track places the point. Only the tracker
determines its position thereafter. A correct match must be accepted and
less than three pixels from the reference in the 640-pixel-wide working
image. A missing match on a visible point lowers recall. A wrong position
or a match on a hidden point counts as a false match. These are Brick's
criteria, so the scores cannot be compared with published leaderboard scores.

Each `track` row gives scene, sampled track index, frame index, visible flag,
found flag, position error, distance from the starting point and tracking
time in microseconds. The summary counts each post-placement step once.
