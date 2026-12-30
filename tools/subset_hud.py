"""Reproduce the embedded HUD font from the upstream CN variable TTF (fonttools 4.69.1)."""
import hashlib
from pathlib import Path
import sys

from fontTools import subset
from fontTools.ttLib import TTFont


DEST = Path(__file__).resolve().parents[1] / "crates/peach-client/fonts/PeachSansCN.ttf"
SHA256 = "25a01e41b5cc99893eb35a6cd2cc7611841dc19eb03cbaf7f0c1de8210f2ba0b"


def main(source):
    if hashlib.sha256(source.read_bytes()).hexdigest() != SHA256:
        sys.exit("Expected SourceHanSansCN-VF.ttf from Adobe release 2.005R")
    font = TTFont(source, recalcTimestamp=False)
    gb2312 = {ord(c) for row in range(0xa1, 0xf8) for cell in range(0xa1, 0xff)
              for c in bytes([row, cell]).decode("gb2312", "ignore")}
    assert len(gb2312) == 7445 and gb2312 <= font.getBestCmap().keys()
    repertoire = gb2312 | set(range(32, 256)) | set(range(0x2000, 0x2070)) | {0x20ac}
    options = subset.Options()
    options.layout_features = []
    options.drop_tables += ["BASE", "vhea", "vmtx", "VVAR", "GPOS", "GSUB", "GDEF"]
    options.name_IDs = list(range(18))
    keep = subset.Subsetter(options=options)
    keep.populate(unicodes=repertoire)
    keep.subset(font)
    # Adobe reserves the name Source. Rename the family and all named instances,
    # retaining the original copyright, designer credits and OFL metadata.
    names = font["name"]
    for record in names.names:
        if record.nameID in (1, 3, 4, 6, 16) or record.nameID >= 256:
            value = record.toUnicode().replace("Source Han Sans CN VF", "Peach Sans CN")
            record.string = value.replace("SourceHanSansCNVF", "PeachSansCN").encode(record.getEncoding())
    DEST.parent.mkdir(exist_ok=True)
    font.save(DEST)
    print(len(font.getBestCmap()), "codepoints", hashlib.sha256(DEST.read_bytes()).hexdigest())


if __name__ == "__main__":
    main(Path(sys.argv[1]))
