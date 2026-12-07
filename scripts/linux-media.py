import ctypes
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
SPEC = json.loads((ROOT / 'scripts/linux-media.json').read_text())


def output(command, env=None):
    return subprocess.check_output(list(map(str, command)), text=True, env=env, stderr=subprocess.STDOUT)


def is_elf(path):
    if not path.is_file():
        return False
    with path.open('rb') as stream:
        return stream.read(4) == b'\x7fELF'


def needed(path):
    return re.findall(r'\(NEEDED\).*?\[(.*?)\]', output(['readelf', '-d', path]))


def media_environment(prefix, plugins):
    env = dict(os.environ)
    env.update(LD_LIBRARY_PATH=str(prefix / 'lib'), GST_PLUGIN_PATH='', GST_PLUGIN_PATH_1_0='', GST_PLUGIN_SYSTEM_PATH=str(plugins), GST_PLUGIN_SYSTEM_PATH_1_0=str(plugins), GST_REGISTRY=str(prefix / 'registry-check.bin'))
    return env


def inspect_plugins(prefix, plugins):
    env = media_environment(prefix, plugins)
    found = sorted(p.name for p in plugins.glob('*.so'))
    expected = sorted('libgst' + name + '.so' for name in SPEC['plugins'])
    if found != expected:
        raise RuntimeError('GStreamer allowlist mismatch: ' + repr((found, expected)))
    rows = []
    for path in sorted(plugins.glob('*.so')):
        text = output(['gst-inspect-1.0', path], env)
        license_match = re.search(r'^  License\s+(.+)$', text, re.M)
        license_name = license_match.group(1) if license_match else ''
        if license_name not in SPEC['pluginLicenses']:
            raise RuntimeError('Unapproved GStreamer licence: ' + str(path) + ': ' + license_name)
        rows.append({'file': path.name, 'license': license_name, 'inspection': text})
    for factory in SPEC['requiredFactories']:
        output(['gst-inspect-1.0', factory], env)
    return rows


def stage(prefix):
    plugins = prefix / 'plugins'
    plugins.mkdir(exist_ok=True)
    for path in plugins.iterdir():
        path.unlink()
    system = Path(os.environ.get('NOSTUVA_GSTREAMER_SYSTEM_PLUGINS') or output(['pkg-config', '--variable=pluginsdir', 'gstreamer-1.0']).strip())
    for name in SPEC['plugins']:
        source = prefix / 'lib/gstreamer-1.0/libgstlibav.so' if name == 'libav' else system / ('libgst' + name + '.so')
        shutil.copy2(source, plugins / source.name)
    rows = inspect_plugins(prefix, plugins)
    (prefix / 'plugin-inspections.json').write_text(json.dumps(rows, indent=2) + '\n')


def dynamic_root(path):
    relative = str(path)
    if 'gstreamer-1.0/libgst' in relative:
        return path.name in {'libgst' + name + '.so' for name in SPEC['plugins']}
    if '/immodules/' in relative:
        return path.name in SPEC['gtkInputModules']
    if '/loaders/' in relative:
        return path.name in SPEC['pixbufLoaders']
    if '/gio/modules/' in relative:
        return path.name in SPEC['gioModules']
    return path.name in {'nostuva', 'AppRun.wrapped', 'WebKitWebProcess', 'WebKitNetworkProcess', 'libwebkit2gtkinjectedbundle.so', 'gst-plugin-scanner', 'libprintbackend-file.so'}


def bundle_closure(appdir, prune=False):
    files = [p for p in appdir.rglob('*') if is_elf(p)]
    by_name = {}
    for path in files:
        if path.name not in SPEC['hostRuntimeLibraries']:
            by_name.setdefault(path.name, []).append(path)
    roots = [p for p in files if dynamic_root(p)]
    keep = set(roots)
    pending = list(roots)
    dependencies = {}
    while pending:
        path = pending.pop()
        dependencies[str(path.relative_to(appdir))] = needed(path)
        for name in dependencies[str(path.relative_to(appdir))]:
            for dependency in by_name.get(name, []):
                if dependency not in keep:
                    keep.add(dependency)
                    pending.append(dependency)
    if prune:
        for path in files:
            if path not in keep:
                path.unlink()
    else:
        extra = [str(p.relative_to(appdir)) for p in files if p not in keep]
        if extra:
            raise RuntimeError('Unreachable bundled ELF files: ' + repr(extra))
    return sorted(keep), dependencies


def library_stem(name):
    return name.split('.so')[0]


def library_policy(name):
    stem = library_stem(name)
    if stem.startswith('libpulsecommon-'):
        stem = 'libpulsecommon'
    matches = [license_name for license_name, names in SPEC['libraries'].items() if stem in names]
    if len(matches) != 1:
        raise RuntimeError('Unapproved or ambiguous transitive library: ' + name)
    return matches[0]


PACKAGE_INDEX = None
PACKAGE_VERSIONS = None


def package_notice(path):
    global PACKAGE_INDEX, PACKAGE_VERSIONS
    if PACKAGE_INDEX is None:
        query = output(['dpkg-query', '-S', '*/*.so*'])
        PACKAGE_INDEX = {}
        for line in query.splitlines():
            if ': ' in line and ':i386: ' not in line:
                package, source = line.split(': ', 1)
                PACKAGE_INDEX.setdefault(Path(source).name, package)
        PACKAGE_VERSIONS = dict(line.split('\t', 1) for line in output(['dpkg-query', '-W', '-f=${binary:Package}\t${Version}\\n']).splitlines())
    package = PACKAGE_INDEX.get(path.name)
    if not package:
        raise RuntimeError('No distribution provenance for ' + path.name)
    name = package.split(':')[0]
    copyright_path = Path('/usr/share/doc') / name / 'copyright'
    if not copyright_path.exists():
        raise RuntimeError('Missing library licence notice: ' + package)
    return package, (PACKAGE_VERSIONS or {})[package], copyright_path


def codec_inventory(prefix):
    library = ctypes.CDLL(str(next((prefix / 'lib').glob('libavcodec.so.*'))))
    library.avcodec_license.restype = ctypes.c_char_p
    library.avcodec_configuration.restype = ctypes.c_char_p
    license_name = library.avcodec_license().decode()
    configuration = library.avcodec_configuration().decode()
    if license_name != 'LGPL version 2.1 or later':
        raise RuntimeError('Unapproved FFmpeg licence: ' + license_name)
    if any(flag in configuration for flag in ['--enable-gpl', '--enable-nonfree', '--enable-lib']):
        raise RuntimeError('Unapproved FFmpeg configuration: ' + configuration)
    iterator = ctypes.c_void_p()
    library.av_codec_iterate.argtypes = [ctypes.POINTER(ctypes.c_void_p)]
    library.av_codec_iterate.restype = ctypes.c_void_p
    library.av_codec_is_encoder.argtypes = [ctypes.c_void_p]
    encoders = 0
    decoders = 0
    while codec := library.av_codec_iterate(ctypes.byref(iterator)):
        if library.av_codec_is_encoder(codec):
            encoders += 1
        else:
            decoders += 1
    if encoders or not decoders:
        raise RuntimeError('FFmpeg must contain decoders only: ' + repr((decoders, encoders)))
    return {'license': license_name, 'configuration': configuration, 'decoders': decoders, 'encoders': encoders}


def audit(appdir, prefix):
    files, dependencies = bundle_closure(appdir)
    bundle_prefix = appdir / 'usr'
    rows = inspect_plugins(bundle_prefix, bundle_prefix / 'lib/gstreamer-1.0')
    (bundle_prefix / 'registry-check.bin').unlink(missing_ok=True)
    env = media_environment(bundle_prefix, bundle_prefix / 'lib/gstreamer-1.0')
    codecs = json.loads(output([sys.executable, __file__, 'codecs', bundle_prefix], env))
    notices = appdir / 'usr/share/doc/nostuva-third-party'
    notices.mkdir(parents=True, exist_ok=True)
    libraries = []
    for path in files:
        if '.so' not in path.name:
            continue
        relative = str(path.relative_to(appdir))
        if dynamic_root(path):
            license_name = 'LGPL-2.1-or-later'
        else:
            license_name = library_policy(path.name)
        if library_stem(path.name) in {'libavcodec', 'libavformat', 'libavutil', 'libavfilter', 'libavdevice', 'libswresample', 'libswscale'}:
            source_notice = prefix / 'share/nostuva-media/FFmpeg-COPYING.LGPLv2.1'
            package, version = 'nostuva-ffmpeg', SPEC['ffmpeg']['version']
        elif path.name == 'libgstlibav.so':
            source_notice = prefix / 'share/nostuva-media/gst-libav-COPYING'
            package, version = 'nostuva-gst-libav', SPEC['gstLibav']['version']
        else:
            package, version, source_notice = package_notice(path)
        destination = notices / (package.replace(':', '_') + '-copyright')
        shutil.copy2(source_notice, destination)
        libraries.append({'file': relative, 'sha256': hashlib.sha256(path.read_bytes()).hexdigest(), 'license': license_name, 'package': package, 'version': version, 'notice': str(destination.relative_to(appdir))})
    shutil.copytree(prefix / 'share/nostuva-media', notices / 'source-build', dirs_exist_ok=True)
    shutil.copy2(ROOT / 'scripts/linux-media.json', notices / 'policy.json')
    text = 'Nostuva dynamically links the libraries in manifest.json. Their copyright and licence notices are included beside this file. FFmpeg is LGPL-2.1-or-later, built without GPL/nonfree code, encoders or external codec libraries. Exact source URLs, checksums and configure arguments are in source-build/nostuva-source.json. Corresponding source must accompany distribution as required by these licences. You may replace/relink these dynamic libraries and reverse engineer for debugging your modifications as permitted by their licences. Codec patent clearance is separate from copyright licensing.\n'
    (notices / 'README.txt').write_text(text)
    result = {'plugins': rows, 'codecs': codecs, 'libraries': libraries, 'dependencies': dependencies}
    (notices / 'manifest.json').write_text(json.dumps(result, indent=2) + '\n')
    return result


def finalize(appdir, prefix):
    bundle_closure(appdir, prune=True)
    shutil.rmtree(appdir / 'usr/share/doc', ignore_errors=True)
    shutil.rmtree(appdir / 'usr/lib/girepository-1.0', ignore_errors=True)
    schemas = appdir / 'usr/share/glib-2.0/schemas'
    for path in schemas.iterdir():
        if path.name not in SPEC['schemas']:
            path.unlink()
    output(['glib-compile-schemas', schemas])
    hook = appdir / 'apprun-hooks/linuxdeploy-plugin-gstreamer.sh'
    text = hook.read_text()
    if 'GST_REGISTRY_REUSE_PLUGIN_SCANNER="no"' not in text:
        raise RuntimeError('Unrecognized linuxdeploy GStreamer hook')
    hook.write_text(text.replace('GST_REGISTRY_REUSE_PLUGIN_SCANNER="no"', 'GST_REGISTRY_REUSE_PLUGIN_SCANNER="yes"'))
    for cache in [*appdir.rglob('loaders.cache'), *appdir.rglob('immodules.cache')]:
        paragraphs = cache.read_text().split('\n\n')
        cache.write_text('\n\n'.join(paragraph for paragraph in paragraphs if not paragraph.startswith('"') or any(p.name in paragraph.split('\n')[0] for p in appdir.rglob('*.so'))) + '\n')
    audit(appdir, prefix)


if __name__ == '__main__':
    action = sys.argv[1]
    prefix = Path(sys.argv[2]).resolve()
    if action == 'codecs':
        print(json.dumps(codec_inventory(prefix)))
    elif action == 'stage':
        stage(prefix)
    elif action == 'finalize':
        finalize(Path(sys.argv[3]).resolve(), prefix)
    elif action == 'audit':
        audit(Path(sys.argv[3]).resolve(), prefix)
    else:
        raise RuntimeError('Unknown action: ' + action)
