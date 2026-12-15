"""FastAPI side of the wire contract. No shared handlers or response code."""
import os
from pathlib import Path as FilePath
import socket
import threading
from typing import Annotated

from fastapi import APIRouter, Cookie, Depends, FastAPI, Form, Header, Path, Query, Response
from fastapi.security import HTTPBasic, HTTPBasicCredentials
from pydantic import BaseModel, ConfigDict, Field
import uvicorn

app = FastAPI(title="Conformance", version="1")
router = APIRouter(prefix="/v1", tags=["printing"])
Identifier = Annotated[int, Path(ge=0, le=2**32 - 1)]


class Lookup(BaseModel):
    id: int
    limit: int
    tags: list[str]
    trace: str
    theme: str | None


@router.get("/presses/{id}", operation_id="lookup")
async def lookup(id: Identifier, x_trace: Annotated[str, Header()],
                 limit: Annotated[int, Query(ge=1, le=100)] = 20,
                 tags: Annotated[list[str], Query()] = [],
                 theme: Annotated[str | None, Cookie()] = None) -> Lookup:
    return Lookup(id=id, limit=limit, tags=tags, trace=x_trace, theme=theme)


class Sheet(BaseModel):
    model_config = ConfigDict(extra="forbid")
    copies: Annotated[int, Field(ge=1, le=100)]


class Job(BaseModel):
    model_config = ConfigDict(extra="forbid")
    display_name: str = Field(alias="displayName")
    sheets: list[Sheet]
    internal_note: str | None = None


class Receipt(BaseModel):
    title: str
    copies: int


@router.post("/jobs", status_code=201, operation_id="create_job")
async def create_job(job: Job) -> Receipt:
    return Receipt(title=job.display_name, copies=sum(sheet.copies for sheet in job.sheets))


class Rename(BaseModel):
    name: str | None = None


@router.patch("/jobs/{id}", operation_id="rename_job")
async def rename_job(id: Identifier, patch: Rename) -> str | None:
    return patch.name if "name" in patch.model_fields_set else "old name"


@router.delete("/jobs/{id}", status_code=204, response_class=Response, operation_id="remove_job")
async def remove_job(id: Identifier) -> Response:
    return Response(status_code=204)


class Label(BaseModel):
    name: Annotated[str, Field(min_length=1, max_length=30)]


@router.post("/labels", operation_id="read_label")
@router.get("/labels", operation_id="find_label")
async def read_label(label: Annotated[Label, Form()]) -> Label:
    return label


async def revision(x_revision: Annotated[int, Header()]) -> None:
    pass


@router.get("/preflight", status_code=204, response_class=Response,
            dependencies=[Depends(revision)], operation_id="preflight")
async def preflight() -> Response:
    return Response(status_code=204)


@router.get("/credential-kind", operation_id="credential_kind")
async def credential_kind(creds: Annotated[HTTPBasicCredentials, Depends(HTTPBasic())]) -> str:
    return "basic"


@router.get("/worker/{id}", operation_id="worker")
def worker(id: Identifier) -> tuple[int, bool]:
    return id, threading.current_thread() != threading.main_thread()


app.include_router(router)
if __name__ == "__main__":
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        FilePath(os.environ["PORT_FILE"]).write_text(str(sock.getsockname()[1]))
        uvicorn.Server(uvicorn.Config(app, loop="asyncio", http="h11", log_level="warning")).run(sockets=[sock])
