import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
SPEC = ROOT / 'scripts/linux-media.json'


def run(command, **options):
    print('+', ' '.join(map(str, command)), flush=True)
    subprocess.run(list(map(str, command)), check=True, **options)


def source_archive(spec, cache, name):
    archive = cache / (name + '.tar.xz')
    if not archive.exists():
        with urllib.request.urlopen(spec['url'], timeout=120) as response:
            archive.write_bytes(response.read())
    if hashlib.sha256(archive.read_bytes()).hexdigest() != spec['sha256']:
        raise RuntimeError('Source checksum mismatch: ' + str(archive))
    source = cache / name
    if not source.exists():
        with tarfile.open(archive) as stream:
            stream.extractall(cache, filter='data')
    return source


def prepare(cache):
    spec = json.loads(SPEC.read_text())
    fingerprint = hashlib.sha256(json.dumps({key: spec[key] for key in ['ffmpeg', 'gstLibav']}, sort_keys=True).encode()).hexdigest()
    prefix = cache / 'prefix'
    marker = prefix / 'nostuva-source.json'
    if marker.exists() and json.loads(marker.read_text())['specSha256'] == fingerprint:
        return prefix
    cache.mkdir(parents=True, exist_ok=True)
    ffmpeg = source_archive(spec['ffmpeg'], cache, 'ffmpeg-' + spec['ffmpeg']['version'])
    libav = source_archive(spec['gstLibav'], cache, 'gst-libav-' + spec['gstLibav']['version'])
    build = cache / 'ffmpeg-build'
    build.mkdir(exist_ok=True)
    configure = [str(ffmpeg / 'configure'), *spec['ffmpeg']['configure']]
    run(configure, cwd=build)
    run(['make', '-j' + os.environ.get('CARGO_BUILD_JOBS', '4')], cwd=build)
    install = cache / 'install'
    run(['make', 'install', 'DESTDIR=' + str(install)], cwd=build)
    shutil.copytree(install / 'usr', prefix, dirs_exist_ok=True)
    for path in (prefix / 'lib/pkgconfig').glob('lib*.pc'):
        path.write_text(path.read_text().replace('/usr', str(prefix)))
    env = dict(os.environ)
    env['PKG_CONFIG_PATH'] = str(prefix / 'lib/pkgconfig') + ':' + env.get('PKG_CONFIG_PATH', '')
    env['LD_LIBRARY_PATH'] = str(prefix / 'lib') + ':' + env.get('LD_LIBRARY_PATH', '')
    meson_build = cache / 'gst-libav-build'
    setup = ['meson', 'setup']
    if (meson_build / 'build.ninja').exists():
        setup.append('--reconfigure')
    run([*setup, meson_build, libav, '--prefix=' + str(prefix), '--libdir=lib', '--buildtype=release', '--wrap-mode=nodownload', '-Dtests=disabled', '-Ddoc=disabled'], env=env)
    run(['meson', 'compile', '-C', meson_build, '-j', os.environ.get('CARGO_BUILD_JOBS', '4')], env=env)
    run(['meson', 'install', '-C', meson_build], env=env)
    notices = prefix / 'share/nostuva-media'
    notices.mkdir(parents=True, exist_ok=True)
    shutil.copy2(ffmpeg / 'COPYING.LGPLv2.1', notices / 'FFmpeg-COPYING.LGPLv2.1')
    shutil.copy2(libav / 'COPYING', notices / 'gst-libav-COPYING')
    manifest = {'specSha256': fingerprint, 'ffmpeg': spec['ffmpeg'], 'gstLibav': spec['gstLibav'], 'configure': configure, 'dynamicLibraries': sorted(p.name for p in (prefix / 'lib').glob('*.so.*'))}
    marker.write_text(json.dumps(manifest, indent=2) + '\n')
    shutil.copy2(marker, notices / marker.name)
    return prefix


if __name__ == '__main__':
    prepare(Path(sys.argv[1]).resolve())
