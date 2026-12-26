"""Prepare local tracking benchmarks. Run from the repository root."""
from hashlib import file_digest
from pathlib import Path
from shutil import copyfileobj
from sys import argv
from tempfile import TemporaryFile
from zipfile import ZipFile

ROOT = Path(".tracking-data")


def kitti(dataset, archive):
    camera = "colored_0" if dataset == "kitti12" else "image_2"
    with ZipFile(archive) as data:
        for i in range(194 if dataset == "kitti12" else 200):
            split = "development" if dataset == "kitti" and i < 160 else "held-out"
            folder = ROOT / split / dataset / f"{i:06}"
            folder.mkdir(parents=True, exist_ok=True)
            for file, source in [
                ("from", camera + "/{:06}_10"),
                ("to", camera + "/{:06}_11"),
                ("flow", "flow_noc/{:06}_10"),
            ]:
                (folder / f"{file}.png").write_bytes(
                    data.read(f"training/{source.format(i)}.png")
                )


def tap(dataset, archive):
    import pickle
    import numpy as np

    class Arrays(pickle.Unpickler):
        def find_class(self, module, name):
            # RoboTAP stores frames as an ndarray with optional video metadata.
            if (module, name) == ("mediapy", "_VideoArray"):
                return np.ndarray
            if (module, name) in {
                ("numpy.core.multiarray", "_reconstruct"),
                ("numpy", "ndarray"),
                ("numpy", "dtype"),
            }:
                return super().find_class(module, name)
            raise pickle.UnpicklingError(f"Unexpected class {module}.{name}")

    if dataset == "davis":
        split = "development"
        member = "tapvid_davis/tapvid_davis.pkl"
        expected = "8d4ed1b232fd27a78bc192e2e1ce943866ff640ab15e43db3bc7b10258bb48f5"
    elif dataset == "robotap1":
        split = "held-out"
        member = "robotap/robotap_split1.pkl"
        expected = "93a305347003ef25f12f906a8354e78f7a8a6001e238a7f4ca06c2ebb3c14424"
    else:
        split = "held-out"
        member = "robotap/robotap_split0.pkl"
        expected = "5fcf3953baca9202e0d1afd8a7d8d70a03e5480921f7ec2ab1240501fc5e1e91"

    # Only load the exact published pickles. A pickle can run arbitrary code.
    with TemporaryFile(dir=ROOT) as file:
        with ZipFile(archive) as data, data.open(member) as source:
            copyfileobj(source, file, length=1024 * 1024)
        file.seek(0)
        if file_digest(file, "sha256").hexdigest() != expected:
            raise ValueError("Unexpected video data, refusing to unpickle")
        file.seek(0)
        videos = Arrays(file).load()

    for index, name in enumerate(sorted(videos)):
        video = videos[name]
        frames = video["video"]
        length, h, w, _ = frames.shape
        # Stop motion can have substantial movement from frame to frame.
        times = np.linspace(0, length - 1, min(32, length), dtype=int)
        points = video["points"][:, times].copy()
        points[video["occluded"][:, times]] = np.nan
        ids = np.linspace(0, len(points) - 1, min(8, len(points)), dtype=int)
        folder = ROOT / split / dataset / f"{index:03}"
        folder.mkdir(parents=True, exist_ok=True)
        frames[times].tofile(folder / "frames.rgb")
        np.savetxt(
            folder / "tracks.txt", points[ids].reshape(len(ids), -1),
            header=f"{w} {h}", comments="", fmt="%.9g"
        )


if __name__ == "__main__":
    dataset, path = argv[1:]
    if dataset in ("kitti", "kitti12"):
        kitti(dataset, path)
    elif dataset in ("davis", "robotap", "robotap1"):
        ROOT.mkdir(exist_ok=True)
        tap(dataset, path)
    else:
        raise ValueError("Choose kitti, kitti12, davis, robotap or robotap1")
