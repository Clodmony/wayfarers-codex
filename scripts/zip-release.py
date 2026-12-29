"""Packs a release folder into its zip, for scripts/package.sh:

  python3 -I scripts/zip-release.py <stage folder> <zip> <commit time>

The entries are sorted, dated to the commit and have fixed permissions. The
zip gets its name, and its .sha256 file, only after check-release.py (beside
this file) has passed it: what lies there under a release's name is fit to be
uploaded. A refused one is deleted; an earlier build stays as it was.
"""
import hashlib, os, subprocess, sys, time, zipfile

stage, out, epoch = sys.argv[1], sys.argv[2], int(sys.argv[3])
date = time.gmtime(max(epoch, 315532800))[:6]
names = ["wayfarers-codex/"] + sorted("wayfarers-codex/" + f for f in os.listdir(os.path.join(stage, "wayfarers-codex")))
tmp = out + ".tmp"
with zipfile.ZipFile(tmp, "w") as z:
    for name in names:
        info = zipfile.ZipInfo(name, date)
        info.create_system = 3  # Unix, so the permissions below count
        if name.endswith("/"):
            info.external_attr = (0o40755 << 16) | 0x10
            z.writestr(info, b"")
            continue
        info.compress_type = zipfile.ZIP_DEFLATED
        mode = 0o755 if name.endswith(".sh") else 0o644
        info.external_attr = (0o100000 | mode) << 16
        with open(os.path.join(stage, name), "rb") as f:
            z.writestr(info, f.read(), compresslevel=9)
check = os.path.join(os.path.dirname(os.path.abspath(__file__)), "check-release.py")
if subprocess.run([sys.executable, "-I", check, tmp]).returncode != 0:
    os.remove(tmp)
    print(f"package: refused, no zip was made ({os.path.basename(out)})", file=sys.stderr)
    sys.exit(1)
with open(tmp, "rb") as f:
    digest = hashlib.sha256(f.read()).hexdigest()
# Never this zip beside another one's sum.
if os.path.exists(out + ".sha256"):
    os.remove(out + ".sha256")
os.replace(tmp, out)
with open(out + ".sha256", "w") as f:
    f.write(f"{digest}  {os.path.basename(out)}\n")
