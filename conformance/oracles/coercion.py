# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["fastapi==0.167.0", "pydantic==2.14.4", "httpx==0.28.1"]
# ///
"""Record native FastAPI/Pydantic JSON/query coercion, including i64 bounds."""
import asyncio
import json
from pathlib import Path
from typing import Annotated

import httpx
from fastapi import FastAPI, Query
from pydantic import BaseModel, Field

FIXTURE = Path(__file__).resolve().parents[2] / "crates/fastrust/tests/fixtures/input-oracle/coercion.json"

app = FastAPI()
I64 = Annotated[int, Field(ge=-(2**63), le=2**63-1)]


class Flag(BaseModel):
    value: bool


class Count(BaseModel):
    value: I64


@app.post("/flags")
async def post_flag(body: Flag):
    return body


@app.get("/flags")
async def get_flag(body: Annotated[Flag, Query()]):
    return body


@app.post("/counts")
async def post_count(body: Count):
    return body


@app.get("/counts")
async def get_count(body: Annotated[Count, Query()]):
    return body


async def main():
    fixture = []
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app=app), base_url="http://oracle") as c:
        for path, raws, texts in [
            ("/flags", ["true","false","0","1","-0.0","1.0","2","0.5","null","[]","{}"],
             ["YES","Y","no","N","On","oFF","T","f","TrUe","fAlSe","0","1"," yes ","+1","01","1.0","","１","truthy"]),
            ("/counts", ["true","false","-1","0","7.0","1e2","-0.0","1.5","1e300","null","[]","{}",
                         "-9223372036854775808","9223372036854775807","-9223372036854775809","9223372036854775808",
                         "9007199254740991.0","9007199254740992.0","9007199254740993.0"],
             ["-1","+7"," 002 ","\t+42\n","\u00a010\u00a0","1_000","0_1.00","-10.000","-.0","1.",
              "1.01","1.0_0","1__0","_1","1_","+_1","+-1","1e3","0x12","１２","٣","",
              "9223372036854775807","9223372036854775808","-9223372036854775808","-9223372036854775809"]),
        ]:
            for method, cases in [("POST", raws+[json.dumps(v,ensure_ascii=False) for v in texts]),("GET",texts)]:
                for raw in cases:
                    if method=="POST":
                        res=await c.post(path, content=('{"value":'+raw+'}').encode(),headers={"content-type":"application/json"})
                    else:
                        res=await c.get(path,params={"value":raw})
                    row = [method,path,raw,res.status_code]
                    if res.is_success:
                        row.append(res.json()["value"])
                    fixture.append(row)
    lines = [json.dumps(r,ensure_ascii=False,separators=(",",":")) for r in fixture]
    FIXTURE.write_text("[\n" + ",\n".join("  "+line for line in lines)+"\n]\n")

if __name__ == "__main__":
    asyncio.run(main())
