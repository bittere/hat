import { spawnSync } from "child_process";
import { createHash } from "crypto";
import {
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  unlinkSync,
  writeFileSync,
} from "fs";
import { join } from "path";

const REPO = "lovell/sharp-libvips";
const ASSET_NAME = "npm-workspace.tar.xz";
// Pinned sharp-libvips release (ships libvips 8.18.8). When bumping, also update the
// checksum and the library filenames in src-tauri/src/platform.rs.
const RELEASE_TAG = "v1.3.5";
const ASSET_SHA256 = "95b67a8127b84d3d2955cfe64cda1e72914ad6e9b9b79fc62ab0933721ce7fb4";
const DOWNLOAD_URL = `https://github.com/${REPO}/releases/download/${RELEASE_TAG}/${ASSET_NAME}`;
const ROOT = join(import.meta.dirname!, "..");
const VENDOR_DIR = join(ROOT, "vendor", "libvips");
const STAGE_DIR = join(ROOT, "src-tauri", "libvips");
const VERSION_FILE = join(VENDOR_DIR, ".release-tag");
const PLATFORM_RS = join(ROOT, "src-tauri", "src", "platform.rs");

function getTargetDouble(): string {
  // Allow override via environment variable (e.g., "darwin-x64", "linux-x64")
  if (process.env.LIBVIPS_TARGET) {
    return process.env.LIBVIPS_TARGET;
  }

  const platformMap: Record<string, string> = {
    win32: "win32",
    darwin: "darwin",
    linux: "linux",
  };
  const archMap: Record<string, string> = {
    x64: "x64",
    arm64: "arm64",
    arm: "arm",
    ia32: "ia32",
    ppc64: "ppc64",
    s390x: "s390x",
    riscv64: "riscv64",
  };
  const platform = platformMap[process.platform];
  const arch = archMap[process.arch];
  if (!platform || !arch) {
    throw new Error(`Unsupported platform/arch: ${process.platform}/${process.arch}`);
  }
  return `${platform}-${arch}`;
}

function verifyChecksum(path: string): void {
  const actual = createHash("sha256").update(readFileSync(path)).digest("hex");
  if (actual !== ASSET_SHA256) {
    unlinkSync(path);
    throw new Error(`Checksum mismatch for ${ASSET_NAME}: expected ${ASSET_SHA256}, got ${actual}`);
  }
}

// The app loads libvips by exact filename, so a mismatch would silently disable compression.
function verifyLibraryName(libDir: string): void {
  const lib = readdirSync(libDir).find((f) => /^libvips.*\.(dll|dylib|so\.[\d.]+)$/.test(f));
  if (!lib) throw new Error(`No libvips library found in ${libDir}`);
  if (!readFileSync(PLATFORM_RS, "utf8").includes(`"${lib}"`)) {
    throw new Error(`${lib} does not match the filename expected by ${PLATFORM_RS}`);
  }
}

async function downloadWithProgress(url: string, outputPath: string): Promise<void> {
  console.log(`Fetching ${url}...`);
  const res = await fetch(url, { redirect: "follow" });
  if (!res.ok) throw new Error(`Download failed: ${res.status}`);
  
  const contentLength = res.headers.get("content-length");
  const total = contentLength ? parseInt(contentLength, 10) : 0;
  
  if (!res.body) throw new Error("Response body is null");
  
  const reader = res.body.getReader();
  const chunks: Uint8Array[] = [];
  let received = 0;
  
  while (true) {
    const { done, value } = await reader.read();
    if (done) break;
    
    chunks.push(value);
    received += value.length;
    
    if (total > 0) {
      const percent = ((received / total) * 100).toFixed(1);
      const mb = (received / 1024 / 1024).toFixed(1);
      const totalMb = (total / 1024 / 1024).toFixed(1);
      console.log(`Downloaded: ${mb}MB / ${totalMb}MB (${percent}%)`);
    }
  }
  
  console.log(`Download complete, writing to disk...`);
  const blob = new Blob(chunks);
  writeFileSync(outputPath, new Uint8Array(await blob.arrayBuffer()));
  console.log(`Written to ${outputPath}`);
}

async function main() {
  const target = getTargetDouble();
  console.log(`Platform: ${process.platform}, Arch: ${process.arch}`);
  console.log(`Target: ${target}`);
  
  const sourceLib = join(VENDOR_DIR, target, "lib");

  const vendoredTag = existsSync(VERSION_FILE) ? readFileSync(VERSION_FILE, "utf8").trim() : null;

  // Download and extract if the pinned release is not already present
  if (vendoredTag !== RELEASE_TAG || !existsSync(sourceLib)) {
    console.log(`Pinned release: ${RELEASE_TAG}`);

    rmSync(VENDOR_DIR, { recursive: true, force: true });
    mkdirSync(VENDOR_DIR, { recursive: true });
    const archivePath = join(VENDOR_DIR, ASSET_NAME);

    await downloadWithProgress(DOWNLOAD_URL, archivePath);
    verifyChecksum(archivePath);

    console.log(`Extracting to ${VENDOR_DIR}...`);
    console.log(`Archive path: ${archivePath}`);
    console.log(`Archive exists: ${existsSync(archivePath)}`);
    
    try {
      // Use spawn-style execution for better control
      const result = spawnSync("tar", ["-xJf", archivePath, "-C", VENDOR_DIR], {
        stdio: "inherit",
      });

      if (result.error) {
        throw result.error;
      }
      if (result.status !== 0) {
        throw new Error(`tar command failed with exit code ${result.status}`);
      }
      console.log(`Extraction completed successfully`);
    } catch (error) {
      console.error(`Tar extraction failed:`, error);
      // Clean up the archive on failure
      if (existsSync(archivePath)) {
        console.log(`Cleaning up failed download...`);
        unlinkSync(archivePath);
      }
      throw error;
    }

    unlinkSync(archivePath);
    console.log(`libvips ${RELEASE_TAG} downloaded and extracted.`);
    
    // Verify the extraction was successful
    if (!existsSync(sourceLib)) {
      console.error(`Expected directory ${sourceLib} not found after extraction.`);
      console.error(`Available directories in ${VENDOR_DIR}:`);
      try {
        console.error(readdirSync(VENDOR_DIR).join("\n"));
      } catch (e) {
        console.error("Could not list directory:", e);
      }
      throw new Error(`Expected directory ${sourceLib} not found after extraction. Check tar archive structure.`);
    }
    writeFileSync(VERSION_FILE, RELEASE_TAG);
  } else {
    console.log("libvips already downloaded, skipping.");
  }

  verifyLibraryName(sourceLib);

  // Stage platform libs to src-tauri/libvips, clearing any previously staged version
  console.log(`Staging libs from ${sourceLib} to ${STAGE_DIR}...`);
  rmSync(STAGE_DIR, { recursive: true, force: true });
  mkdirSync(STAGE_DIR, { recursive: true });
  cpSync(sourceLib, STAGE_DIR, { recursive: true });

  console.log(`Successfully staged libs to ${STAGE_DIR}`);
}

main().catch((err) => {
  console.error("Fatal error:", err);
  process.exit(1);
});
