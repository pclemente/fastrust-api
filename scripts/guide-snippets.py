"""Check (or refresh with --write) tutorial excerpts against compiled Rust sources."""
from pathlib import Path
import re
import sys

root=Path(__file__).resolve().parents[1]
pattern=re.compile(r"(?P<tag><!-- source: (?P<name>[\w./-]+)(?:#(?P<part>[\w-]+))? -->\n```rust\n)(?P<code>.*?)^\x60\x60\x60", re.M|re.S)
n=0
stale=[]
for doc in sorted((root/"docs/tutorial").glob("*.md")):
    def sync(m):
        global n
        n+=1
        path=root/m["name"]
        source=path.read_text()
        if section:=m["part"]:
            start=f"// guide:start {section}\n"
            stop=f"// guide:end {section}"
            if source.count(start)!=1 or source.count(stop)!=1:
                raise ValueError(f"Missing or duplicated section {section} in {path}")
            source=source.split(start,1)[1].split(stop,1)[0]
        return m["tag"]+source.rstrip()+"\n```"
    text=doc.read_text()
    result=pattern.sub(sync,text)
    if result!=text:
        stale.append(doc.name)
        if "--write" in sys.argv: doc.write_text(result)
if not n: raise SystemExit("No executable guide excerpts found")
if stale and "--write" not in sys.argv:
    raise SystemExit("Refresh these excerpts with scripts/guide-snippets.py --write: "+", ".join(stale))
print(f"Checked {n} source excerpts.")
