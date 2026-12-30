"""Run the unmodified Lua client on a Windows runner without system Lua."""
from hashlib import sha256
from io import BytesIO
from pathlib import Path
import sys
import tarfile
from urllib.request import urlopen
from zipfile import ZipFile

from lupa.lua54 import LuaRuntime


def dkjson():
    for url in ('https://dkolf.de/dkjson-lua/dkjson-2.8.lua',
                'https://luarocks.org/manifests/dhkolf/dkjson-2.8-1.src.rock'):
        try:
            with urlopen(url, timeout=15) as stream:
                data = stream.read(100000)
            if url.endswith('.rock'):
                if sha256(data).hexdigest() != '3d8de09cd43a60a005ac769ee1cedc515952c892d63cba9ac925ed02afc98091':
                    continue
                with ZipFile(BytesIO(data)) as archive:
                    with tarfile.open(fileobj=BytesIO(archive.read('dkjson-2.8.tar.gz'))) as source:
                        data = source.extractfile('dkjson-2.8/dkjson.lua').read()
            if sha256(data).hexdigest() == 'eb3bf160688fb395a2db6bc52eeff4f7855a6321d2b41bdc754554d13f4e7d44':
                return data
        except OSError as exc:
            print(exc, file=sys.stderr)
    raise RuntimeError('Unable to load pinned dkjson 2.8')


lua = LuaRuntime()
lua.globals().arg = lua.table_from([sys.argv[1]])
lua.globals().package.loaded.dkjson = lua.execute(dkjson())
root = Path(__file__).parent
lua.globals().package.loaded.peach = lua.execute((root / 'peach.lua').read_bytes())
lua.execute((root / 'smoke.lua').read_bytes())
