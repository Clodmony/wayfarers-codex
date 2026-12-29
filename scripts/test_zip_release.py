"""zip-release.py on made-up release folders: python3 -I scripts/test_zip_release.py"""
import hashlib, os, shutil, subprocess, sys, tempfile, unittest

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(SCRIPTS)
# The head of a 64-bit Windows DLL, and nothing behind it.
DLL = b"MZ".ljust(0x3C, b"\0") + (0x40).to_bytes(4, "little") + b"PE\0\0\x64\x86".ljust(22, b"\0") + (0x2000).to_bytes(2, "little")


class ZipRelease(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp(dir=os.environ.get("CODEX_SCRATCH"))
        self.addCleanup(shutil.rmtree, self.dir)
        self.files = os.path.join(self.dir, "stage", "wayfarers-codex")
        self.zip = os.path.join(self.dir, "wayfarers-codex-1.zip")
        os.makedirs(self.files)
        for f in ["dist/wayfarers-codex.me3", "dist/wayfarers-codex-coop.me3", "README.md", "MANUAL.md", "LICENSE-MIT", "LICENSE-APACHE"]:
            shutil.copy(os.path.join(ROOT, f), self.files)
        self.put("THIRD-PARTY-NOTICES.txt", b"notices")
        self.put("wayfarers_codex.dll", DLL)

    def put(self, name, data):
        with open(os.path.join(self.files, name), "wb") as f:
            f.write(data)

    def pack(self):
        run = [sys.executable, "-I", os.path.join(SCRIPTS, "zip-release.py"), os.path.join(self.dir, "stage"), self.zip, "1700000000"]
        return subprocess.run(run, capture_output=True, text=True)

    def lying_there(self):
        return sorted(f for f in os.listdir(self.dir) if f != "stage")

    def read(self, path):
        with open(path, "rb") as f:
            return f.read()

    def test_a_refused_zip_never_has_the_release_name(self):
        self.put("wayfarers_codex.dll", DLL + b"wayfarers_codex_TEST_BUILD")
        run = self.pack()
        self.assertEqual(run.returncode, 1, run.stdout)
        self.assertIn("has test code", run.stdout)
        self.assertEqual(self.lying_there(), [])
        # Nor does it touch an earlier build.
        self.put("wayfarers_codex.dll", DLL)
        self.assertEqual(self.pack().returncode, 0)
        before = self.read(self.zip), self.read(self.zip + ".sha256")
        self.put("extra.exe", b"MZ")
        self.assertEqual(self.pack().returncode, 1)
        self.assertEqual((self.read(self.zip), self.read(self.zip + ".sha256")), before)
        self.assertEqual(len(self.lying_there()), 2)

    def test_a_good_zip_has_its_own_sum(self):
        with open(self.zip + ".sha256", "w") as f:
            f.write("an earlier build's\n")
        run = self.pack()
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
        digest = hashlib.sha256(self.read(self.zip)).hexdigest()
        self.assertEqual(self.read(self.zip + ".sha256").decode(), f"{digest}  wayfarers-codex-1.zip\n")


if __name__ == "__main__":
    unittest.main()
