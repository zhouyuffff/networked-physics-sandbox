from pathlib import Path
import subprocess
import zipfile

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "deliverables" / "联网物理沙盒_完整项目.zip"
PREFIX = Path("networked-physics-sandbox")
tracked = subprocess.check_output(["git", "ls-files"], cwd=ROOT, text=True, encoding="utf-8").splitlines()
release_files = [ROOT / "release" / name for name in ("sandbox-server.exe", "sandbox-client.exe", "physics-analysis.exe")]
documents = [
    ROOT / "deliverables" / "联网物理沙盒_项目报告.docx",
    ROOT / "deliverables" / "联网物理沙盒_答辩.pptx",
    ROOT / "deliverables" / "联网物理沙盒_英文答辩讲稿.docx",
]
required = [ROOT / name for name in ("Cargo.toml", "Cargo.lock", "README.md", "docs/REPORT.md")]
for file in required + release_files + documents:
    if not file.is_file() or file.stat().st_size == 0:
        raise RuntimeError(f"Missing or empty deliverable: {file}")

history = subprocess.check_output(
    ["git", "log", "--oneline", "--decorate", "--stat"], cwd=ROOT, text=True, encoding="utf-8"
)
with zipfile.ZipFile(OUTPUT, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=7) as archive:
    for relative in tracked:
        file = ROOT / relative
        if file.is_file():
            archive.write(file, (PREFIX / relative).as_posix())
    for file in release_files + documents:
        archive.write(file, (PREFIX / file.relative_to(ROOT)).as_posix())
    archive.writestr((PREFIX / "git-history.txt").as_posix(), history)

with zipfile.ZipFile(OUTPUT) as archive:
    bad = archive.testzip()
    if bad:
        raise RuntimeError(f"ZIP CRC verification failed: {bad}")
    names = set(archive.namelist())
    expected = {
        f"{PREFIX}/Cargo.toml",
        f"{PREFIX}/src/bin/server.rs",
        f"{PREFIX}/src/bin/client.rs",
        f"{PREFIX}/release/sandbox-server.exe",
        f"{PREFIX}/release/sandbox-client.exe",
        f"{PREFIX}/deliverables/联网物理沙盒_项目报告.docx",
        f"{PREFIX}/deliverables/联网物理沙盒_答辩.pptx",
        f"{PREFIX}/deliverables/联网物理沙盒_英文答辩讲稿.docx",
        f"{PREFIX}/artifacts/integrator_comparison.csv",
    }
    missing = expected - names
    if missing:
        raise RuntimeError(f"ZIP is missing: {sorted(missing)}")
    print(f"{OUTPUT}\n{len(names)} files; CRC check passed; {OUTPUT.stat().st_size} bytes")
