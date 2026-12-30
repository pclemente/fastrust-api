# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["fastapi==0.170.5", "pydantic==2.14.4", "httpx==0.28.1", "python-multipart==0.0.26"]
# ///
"""Record FastAPI input handling for the Rust fixture replay in input_oracle.rs."""
import asyncio
import json
from pathlib import Path
from typing import Annotated

import httpx
from fastapi import Depends, FastAPI, File, Form, UploadFile
from fastapi.security import OAuth2PasswordRequestForm, OAuth2PasswordRequestFormStrict
from pydantic import BaseModel, Field

FIXTURE = Path(__file__).resolve().parents[2] / "crates/fastrust/tests/fixtures/input-oracle/cases.json"

app = FastAPI()


class Line(BaseModel):
    name: Annotated[str, Field(min_length=2, max_length=10)]
    quantity: Annotated[int, Field(strict=True, ge=1, le=10)]


class Order(BaseModel):
    items: list[Line] = Field(alias="lineItems")


@app.post("/orders")
def required(order: Order):
    return len(order.items)


@app.post("/optional")
def optional(order: Order | None = None):
    return None if order is None else len(order.items)


class Batch(BaseModel):
    items: list[Line]


@app.post("/batch")
def batch(order: Batch):
    return len(order.items)


class PublicAccount(BaseModel):
    user_id: int = Field(serialization_alias="id")


@app.post("/public-account", response_model=PublicAccount)
def public_account():
    return {"user_id": 7, "password_hash": "not-a-real-hash"}


@app.post("/invalid-output", response_model=Line)
def invalid_output():
    return {"name": "secret", "quantity": 12}


type Tags = list[str]
type Attachments = list[UploadFile]


class Label(BaseModel):
    title: str
    tag: Tags = []


@app.post("/labels")
def label(fields: Annotated[Label, Form()]):
    return fields


@app.post("/files")
async def upload(title: Annotated[str, Form()], cover: Annotated[UploadFile, File()],
                 attachments: Annotated[Attachments | None, File()] = None):
    return [title, cover.filename, len(await cover.read()), [f.filename for f in attachments or []]]


def grant(f):
    return [f.grant_type, f.username, f.scopes, f.client_id, f.client_secret is not None]


@app.post("/tokens")
def token(f: Annotated[OAuth2PasswordRequestForm, Depends()]):
    return grant(f)


@app.post("/strict-tokens")
def strict_token(f: Annotated[OAuth2PasswordRequestFormStrict, Depends()]):
    return grant(f)


def multipart(parts):
    data = []
    for key, name, value in parts:
        disp = f'Content-Disposition: form-data; name="{key}"'
        if name is not None:
            disp += f'; filename="{name}"\r\nContent-Type: application/octet-stream'
        data.extend(["--oracle", disp, "", value])
    data.append("--oracle--\r\n")
    return "\r\n".join(data)


JSON = "application/json"
FORM = "application/x-www-form-urlencoded"
MULTI = "multipart/form-data; boundary=oracle"
good = '{"lineItems":[{"name":"tea","quantity":2}]}'
rows = [
    ("response filters fields and uses output alias", "/public-account", None, ""),
    ("invalid response is an internal error", "/invalid-output", None, ""),
    ("missing required, no content type", "/orders", None, ""),
    ("missing required with JSON header", "/orders", JSON, ""),
    ("missing optional with JSON header", "/optional", JSON, ""),
    ("explicit null, optional", "/optional", JSON, "  null  "),
    ("explicit null, required model", "/orders", JSON, "null"),
    ("optional populated", "/optional", JSON, good),
    ("JSON suffix and charset", "/orders", "application/vnd.test+json; charset=utf-8", good),
    ("missing alias field", "/orders", JSON, "{}"),
    ("missing nested field", "/orders", JSON, '{"lineItems":[{"name":"tea"}]}'),
    ("nested type rejected (strict)", "/orders", JSON, '{"lineItems":[{"name":"tea","quantity":"2"}]}'),
    ("empty whitespace syntax", "/orders", JSON, " "),
    ("unexpected EOF", "/orders", JSON, "{"),
    ("trailing characters", "/orders", JSON, good + " !"),
    ("unicode and multiline syntax", "/orders", JSON, '{\n"é":"ç",\n"x": !\n}'),
    ("syntax outranks earlier invalid model field", "/orders", JSON, '{"lineItems":false,"x":!}'),
    ("multiple business constraints", "/batch", JSON, '{"items":[{"name":"x","quantity":0}]}'),
    ("upper bounds", "/batch", JSON, '{"items":[{"name":"this is too long","quantity":11}]}'),
    ("urlencoded repeated fields", "/labels", FORM, "title=tea&tag=hot&tag=cold"),
    ("multipart repeated text", "/labels", MULTI, multipart([("title", None, "tea"), ("tag", None, "hot"), ("tag", None, "cold")])),
    ("missing entire file form", "/files", None, ""),
    ("file and text model", "/files", MULTI, multipart([("title", None, "receipt"), ("cover", "a.txt", "tea")])),
    ("missing required file", "/files", MULTI, multipart([("title", None, "receipt")])),
    ("repeat last single and ordered list", "/files", MULTI, multipart([
        ("cover", "old.txt", "a"), ("attachments", "01.txt", "a"), ("title", None, "x"),
        ("cover", "new.txt", "hello"), ("attachments", "02.txt", "b")])),
    ("password grant", "/tokens", FORM, "username=person&password=not-real&scope=posts%3Aread++profile&client_id=demo&client_secret=not-real"),
    ("password grant strict", "/strict-tokens", FORM, "grant_type=password&username=person&password=not-real"),
    ("strict grant_type missing", "/strict-tokens", FORM, "username=person&password=not-real"),
    ("bad grant_type", "/tokens", FORM, "username=person&password=not-real&grant_type=other"),
    ("missing grant fields", "/strict-tokens", None, ""),
]


async def generate():
    cases = []
    async with httpx.AsyncClient(transport=httpx.ASGITransport(app=app, raise_app_exceptions=False), base_url="http://oracle") as client:
        for name, path, media, data in rows:
            res = await client.post(path, content=data.encode(), headers={"Content-Type": media} if media else {})
            body = res.json() if res.headers.get("content-type","").startswith("application/json") else res.text
            if res.status_code == 422:
                # Pydantic echoes the rejected input, FastRust intentionally does not.
                # Abstract error messages from the JSON parser are also library-specific.
                for issue in body["detail"]:
                    issue.pop("input", None)
                    if issue["type"] == "json_invalid":
                        issue.pop("ctx", None)
            cases.append(dict(name=name,path=path,media=media,data=data,status=res.status_code,body=body))
    text = "[\n" + ",\n".join("  " + json.dumps(c,ensure_ascii=False,separators=(",", ":")) for c in cases) + "\n]\n"
    FIXTURE.write_text(text)


if __name__ == "__main__":
    asyncio.run(generate())
