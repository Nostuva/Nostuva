import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, lstatSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";

export const SYMBOL_TARGETS = {
  linux: "x86_64-unknown-linux-gnu",
  windows: "x86_64-pc-windows-msvc",
  macos: "aarch64-apple-darwin",
  android: "aarch64-linux-android",
};

export function runTool(command, args) {
  const result = spawnSync(command, args, { encoding: "utf8", maxBuffer: 32 * 1024 * 1024 });
  if (result.error || result.status !== 0) throw new Error(`${command} failed: ${result.error?.message ?? result.stderr}`);
  return result.stdout;
}

export function symbolFiles(directory, prefix = "") {
  return readdirSync(join(directory, prefix), { withFileTypes: true }).flatMap(entry => {
    const name = join(prefix, entry.name);
    if (entry.isSymbolicLink()) throw new Error(`symbol symlink forbidden: ${name}`);
    if (entry.isDirectory()) return symbolFiles(directory, name);
    if (!entry.isFile()) throw new Error(`not a regular symbol file: ${name}`);
    return [name];
  }).sort();
}


export function assertPrivateFrontend(directory) {
  const files = symbolFiles(directory);
  if (!files.length) throw new Error("frontend bundle is empty");
  for (const name of files) {
    if (name.endsWith(".map")) throw new Error(`source map in shipped frontend: ${name}`);
    if (/\.(?:[cm]?js|css)$/.test(name) && /[#@]\s*sourceMappingURL\s*=/.test(readFileSync(join(directory, name), "utf8"))) throw new Error(`source map reference in ${name}`);
  }
}

// Vite emits these for raw asset modules such as an imported SVG.
const isEmptyAssetMap = map => map.sources.length === 0 && map.mappings === "" && (map.sourcesContent === undefined || (Array.isArray(map.sourcesContent) && map.sourcesContent.length === 0));
const hasEverySource = map => map.sources.length > 0 && Array.isArray(map.sourcesContent) && map.sourcesContent.length === map.sources.length;

function requireMaps(directory) {
  const files = symbolFiles(directory).filter(name => name.endsWith(".map"));
  if (!files.length) throw new Error("frontend symbols missing");
  let mappedSources = 0;
  for (const name of files) {
    const map = JSON.parse(readFileSync(join(directory, name), "utf8"));
    if (map.version !== 3 || !Array.isArray(map.sources) || typeof map.mappings !== "string" || !(isEmptyAssetMap(map) || hasEverySource(map))) throw new Error(`invalid source map: ${name}`);
    if (map.mappings && map.sourcesContent?.some(source => source?.length)) mappedSources++;
  }
  if (!mappedSources) throw new Error("frontend symbols lack source/line information");
}

function elfIdentity(binary, readelf) {
  const sections = runTool(readelf, ["--file-header", "--sections", "--notes", binary]);
  const buildId = sections.match(/Build ID: ([a-f0-9]+)/i)?.[1];
  if (!buildId || !sections.includes(".eh_frame")) throw new Error("ELF build id or unwind information missing");
  return { buildId, sections };
}

export function pdbIdentity(pdb) {
  if (!pdb.subarray(0, 32).toString().startsWith("Microsoft C/C++ MSF 7.00")) throw new Error("Windows MSVC PDB missing or not MSF 7.00");
  const blockSize = pdb.readUInt32LE(32);
  const directorySize = pdb.readUInt32LE(44);
  if (blockSize < 512 || blockSize > 65536 || directorySize > pdb.length) throw new Error("invalid PDB block directory");
  const map = pdb.readUInt32LE(52) * blockSize;
  const blocks = Math.ceil(directorySize / blockSize);
  const directory = Buffer.concat(Array.from({ length: blocks }, (_, index) => {
    const offset = pdb.readUInt32LE(map + index * 4) * blockSize;
    if (offset + blockSize > pdb.length) throw new Error("invalid PDB directory block");
    return pdb.subarray(offset, offset + blockSize);
  })).subarray(0, directorySize);
  const streams = directory.readUInt32LE(0);
  if (streams < 2 || streams * 4 + 4 > directory.length) throw new Error("invalid PDB stream directory");
  const firstSize = directory.readUInt32LE(4);
  const infoSize = directory.readUInt32LE(8);
  const firstBlocks = firstSize === 0xffffffff ? 0 : Math.ceil(firstSize / blockSize);
  const infoBlock = directory.readUInt32LE(4 + streams * 4 + firstBlocks * 4) * blockSize;
  if (infoSize < 28 || infoBlock + 28 > pdb.length) throw new Error("PDB identity stream missing");
  return Buffer.concat([pdb.subarray(infoBlock + 12, infoBlock + 28), pdb.subarray(infoBlock + 8, infoBlock + 12)]).toString("hex");
}

const NO_CODEVIEW = "executable has no CodeView PDB identity";

function peDebugDirectory(pe) {
  const header = pe.length >= 0x40 && pe.subarray(0, 2).toString("latin1") === "MZ" ? pe.readUInt32LE(0x3c) : -1;
  if (header < 0 || header + 24 > pe.length || pe.subarray(header, header + 4).toString("latin1") !== "PE\0\0") throw new Error("executable is not a PE file");
  const optional = header + 24;
  const optionalSize = pe.readUInt16LE(header + 20);
  if (optionalSize < 168 || optional + optionalSize > pe.length || pe.readUInt16LE(optional) !== 0x20b || pe.readUInt32LE(optional + 108) < 7) throw new Error("executable is not PE32+ with a debug directory");
  const rva = pe.readUInt32LE(optional + 160);
  const size = pe.readUInt32LE(optional + 164);
  const sectionTable = optional + optionalSize;
  const sectionCount = pe.readUInt16LE(header + 6);
  if (!rva || !size || size % 28 || sectionTable + sectionCount * 40 > pe.length) throw new Error(NO_CODEVIEW);
  const section = Array.from({ length: sectionCount }, (_, index) => sectionTable + index * 40)
    .find(entry => pe.readUInt32LE(entry + 20) > 0 && rva >= pe.readUInt32LE(entry + 12) && rva + size <= pe.readUInt32LE(entry + 12) + pe.readUInt32LE(entry + 16));
  if (section === undefined) throw new Error(NO_CODEVIEW);
  const offset = rva - pe.readUInt32LE(section + 12) + pe.readUInt32LE(section + 20);
  if (offset + size > pe.length) throw new Error(NO_CODEVIEW);
  return Array.from({ length: size / 28 }, (_, index) => offset + index * 28);
}

export function peCodeView(pe) {
  const records = peDebugDirectory(pe)
    .filter(entry => pe.readUInt32LE(entry + 12) === 2)
    .map(entry => ({ size: pe.readUInt32LE(entry + 16), offset: pe.readUInt32LE(entry + 24) }));
  const [record] = records;
  if (records.length !== 1 || !record.offset || record.size < 24 || record.offset + record.size > pe.length || pe.subarray(record.offset, record.offset + 4).toString("latin1") !== "RSDS") throw new Error(NO_CODEVIEW);
  return pe.subarray(record.offset + 4, record.offset + 24).toString("hex");
}

export function copyAndroidLibraries(binary, directory, prebuilts = ["src-tauri/gen/android/app/src/main/jniLibs/arm64-v8a", "src-tauri/gen/android/app/build/generated/onnxruntimeJniLibs/arm64-v8a"]) {
  const abi = join(directory, "arm64-v8a");
  mkdirSync(abi, { recursive: true, mode: 0o700 });
  copyFileSync(binary, join(abi, basename(binary)));
  for (const prebuilt of prebuilts.filter(path => existsSync(path))) {
    if (lstatSync(prebuilt).isSymbolicLink()) throw new Error("Android prebuilt directory symlink forbidden");
    for (const entry of readdirSync(prebuilt, { withFileTypes: true })) {
      if (entry.name === basename(binary) || !entry.name.endsWith(".so")) continue;
      if (!entry.isFile()) throw new Error(`Android prebuilt symlink or non-file forbidden: ${entry.name}`);
      copyFileSync(join(prebuilt, entry.name), join(abi, entry.name));
    }
  }
}

export function collectSymbols({ platform, binary, directory, frontend = "build", tag, commit, build }) {
  if (!SYMBOL_TARGETS[platform] || !/^v\d+\.\d+\.\d+$/.test(tag) || !/^[a-f0-9]{40}$/.test(commit) || !/^[A-Za-z0-9._-]+$/.test(build)) throw new Error("invalid symbol provenance");
  if (existsSync(join(directory, "manifest.json"))) throw new Error("symbols already collected; refusing to replace matching files");
  assertPrivateFrontend(frontend);
  requireMaps(join(directory, "frontend"));
  const native = join(directory, "native");
  mkdirSync(native, { recursive: true, mode: 0o700 });
  const before = lstatSync(binary).size;
  let identity;
  if (platform === "linux" || platform === "android") {
    const ndkBin = process.env.ANDROID_NDK_HOME && join(process.env.ANDROID_NDK_HOME, "toolchains/llvm/prebuilt/linux-x86_64/bin");
    const objcopy = platform === "android" ? join(ndkBin, "llvm-objcopy") : (process.env.OBJCOPY ?? "objcopy");
    const readelf = platform === "android" ? join(ndkBin, "llvm-readelf") : (process.env.READELF ?? "readelf");
    identity = elfIdentity(binary, readelf);
    if (!(platform === "android" ? /Machine:\s+AArch64/ : /Machine:\s+Advanced Micro Devices X86-64/).test(identity.sections)) throw new Error("ELF target architecture mismatch");
    if (!identity.sections.includes(".debug_info") || !identity.sections.includes(".debug_line")) throw new Error("ELF line debug information missing");
    if (platform === "android") {
      copyAndroidLibraries(binary, native);
    } else {
      const debug = join(native, basename(binary) + ".debug");
      runTool(objcopy, ["--only-keep-debug", binary, debug]);
      runTool(objcopy, ["--strip-all", "--remove-section=.debug_gdb_scripts", binary]);
      runTool(objcopy, [`--add-gnu-debuglink=${resolve(debug)}`, binary]);
      const shipped = elfIdentity(binary, readelf);
      if (shipped.buildId !== identity.buildId || !shipped.sections.includes(".gnu_debuglink") || /\s\.debug_/.test(shipped.sections)) throw new Error("ELF split verification failed");
      copyFileSync(binary, join(native, basename(binary)));
    }
    delete identity.sections;
  } else if (platform === "windows") {
    const pdb = binary.replace(/\.exe$/, ".pdb");
    const pdbCodeView = pdbIdentity(readFileSync(pdb));
    const pe = readFileSync(binary);
    const header = pe.readUInt32LE(0x3c);
    if (pe.readUInt16LE(header + 4) !== 0x8664) throw new Error("Windows target architecture mismatch");
    const sectionTable = header + 24 + pe.readUInt16LE(header + 20);
    const sectionNames = Array.from({ length: pe.readUInt16LE(header + 6) }, (_, index) => pe.subarray(sectionTable + index * 40, sectionTable + index * 40 + 8).toString());
    if (pe.readUInt32LE(header + 16) !== 0 || sectionNames.some(name => name.startsWith(".debug"))) throw new Error("Windows executable has embedded debug symbols");
    identity = { codeView: peCodeView(pe) };
    if (identity.codeView !== pdbCodeView) throw new Error("PDB GUID/age does not match executable");
    copyFileSync(binary, join(native, basename(binary)));
    copyFileSync(pdb, join(native, basename(pdb)));
  } else {
    const dsym = join(native, basename(binary) + ".dSYM");
    runTool("dsymutil", [binary, "-o", dsym]);
    const uuid = runTool("dwarfdump", ["--uuid", binary]).match(/UUID: ([A-F0-9-]+)/)?.[1];
    if (!uuid || !runTool("dwarfdump", ["--uuid", dsym]).includes(uuid)) throw new Error("dSYM UUID mismatch");
    if (!runTool("dwarfdump", ["--debug-line=0", dsym]).includes("file_names[")) throw new Error("dSYM line information missing");
    runTool("strip", ["-S", "-x", binary]);
    identity = { uuid };
    copyFileSync(binary, join(native, basename(binary)));
  }
  const files = symbolFiles(directory).map(name => {
    const data = readFileSync(join(directory, name));
    return { name, size: data.length, sha256: createHash("sha256").update(data).digest("hex") };
  });
  const manifest = { schema: 1, tag, commit, build, platform, target: SYMBOL_TARGETS[platform], identity, binaryBytesBefore: before, binaryBytesShipped: lstatSync(binary).size, files };
  writeFileSync(join(directory, "manifest.json"), JSON.stringify(manifest, null, 2) + "\n", { mode: 0o600 });
  validateSymbols(directory);
  return manifest;
}

export function validateSymbols(directory) {
  const manifest = JSON.parse(readFileSync(join(directory, "manifest.json"), "utf8"));
  const files = symbolFiles(directory).filter(name => name !== "manifest.json");
  if (manifest.schema !== 1 || SYMBOL_TARGETS[manifest.platform] !== manifest.target || JSON.stringify(files) !== JSON.stringify(manifest.files.map(file => file.name))) throw new Error("symbol manifest/target/file list mismatch");
  for (const file of manifest.files) {
    const data = readFileSync(join(directory, file.name));
    if (file.size !== data.length || file.sha256 !== createHash("sha256").update(data).digest("hex")) throw new Error(`symbol checksum mismatch: ${file.name}`);
  }
  requireMaps(join(directory, "frontend"));
  const expected = { linux: ["native/nostuva", "native/nostuva.debug"], windows: ["native/nostuva.exe", "native/nostuva.pdb"], macos: ["native/nostuva", "native/nostuva.dSYM/Contents/Resources/DWARF/nostuva"], android: ["native/arm64-v8a/libapp_lib.so"] }[manifest.platform];
  if (!expected || expected.some(name => !files.includes(name))) throw new Error("target native symbols missing");
  return manifest;
}

if (import.meta.path === process.argv[1]) {
  try {
    const [action, platform, binary, directory] = process.argv.slice(2);
    if (action !== "collect") throw new Error("usage: symbols.mjs collect <platform> <binary> <symbols-dir>");
    const manifest = collectSymbols({ platform, binary, directory, tag: process.env.RELEASE_TAG, commit: runTool("git", ["rev-parse", "HEAD"]).trim(), build: `${process.env.GITHUB_RUN_ID ?? "local"}-${process.env.GITHUB_RUN_ATTEMPT ?? "1"}` });
    console.log(`symbols: kept ${manifest.target} ${manifest.files.length} files`);
    console.log(JSON.stringify({ target: manifest.target, commit: manifest.commit, build: manifest.build, nativeFiles: manifest.files.filter(file => file.name.startsWith("native/")).map(({ name, size }) => ({ name, size })) }));
  } catch (error) {
    console.error(`symbols: ${error.message}`);
    process.exit(1);
  }
}
