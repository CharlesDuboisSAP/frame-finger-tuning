"""Combine the release archive and launcher helpers without including local settings."""
import sys,tarfile,io
from pathlib import Path
with tarfile.open(sys.argv[1],"r:gz") as base,tarfile.open(sys.argv[2],"w:gz") as bundle:
    for member in base:
        if not member.isfile() or Path(member.name).name!=member.name:raise ValueError(member.name)
        bundle.addfile(member,base.extractfile(member))
    for name in ("quick.sh","reference.py","curl-upgrade.py","compatibility.py","compatibility.tsv"):
        b=(Path(__file__).parent.parent/name if name.endswith('.tsv') else Path(__file__).with_name(name)).read_bytes().replace(b'\r\n',b'\n')
        t=tarfile.TarInfo(name)
        t.size=len(b)
        t.mode=0o755 if name=="quick.sh" else 0o644
        bundle.addfile(t,io.BytesIO(b))
