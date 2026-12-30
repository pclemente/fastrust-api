"""FastAPI side of the wire contract. No shared handlers or response code."""
from collections import abc
from contextlib import asynccontextmanager
from datetime import datetime
from decimal import Decimal
import os
from pathlib import Path as FilePath
import socket
import threading
from typing import Annotated

from fastapi import APIRouter, Cookie, Depends, FastAPI, Form, Header, Path, Query, Response
from fastapi.responses import EventSourceResponse
from fastapi.security import HTTPBasic, HTTPBasicCredentials
from pydantic import BaseModel, ConfigDict, Field, PlainSerializer
import uvicorn

app = FastAPI(title="Conformance", version="1")
tools = app.mcp()
router = APIRouter(prefix="/v1", tags=["printing"])
Identifier = Annotated[int, Path(ge=0, le=2**32 - 1)]


# Bare annotations intentionally exercise FastAPI 0.170.2. Pydantic and
# jsonable_encoder serialize the same Decimal differently on these two paths.
@router.get("/prices/text", operation_id="price_text")
def price_text() -> abc.Iterator:
    yield Decimal("12.34")
    yield Decimal("5.60")


@router.get("/prices/numbers", operation_id="price_numbers")
def price_numbers() -> abc.Iterable:
    yield Decimal("12.34")
    yield Decimal("5.60")


@router.get("/events", operation_id="events", response_class=EventSourceResponse)
async def events() -> abc.AsyncIterator:
    yield 1
    yield 2


ItemId = Annotated[int, PlainSerializer(str, return_type=str)]


@router.get("/item-ids", operation_id="item_ids")
@router.get("/item-events", operation_id="item_events", response_class=EventSourceResponse)
async def item_ids() -> Annotated[abc.AsyncIterator[ItemId], "Print job IDs"]:
    yield 1
    yield 9_007_199_254_740_993


class Stock(BaseModel):
    available: int


@tools.tool
@router.get("/stock/{item}", operation_id="stock")
async def get_stock(item: str) -> Stock:
    """Check the number of units available at the print shop."""
    return Stock(available=5 if item == "paper" else 0)


type Tags = list[str]


class Lookup(BaseModel):
    id: int
    limit: int
    tags: Tags
    trace: str
    theme: str | None


@router.get("/presses/{id}", operation_id="lookup")
async def lookup(id: Identifier, x_trace: Annotated[str, Header()],
                 limit: Annotated[int, Query(ge=1, le=100)] = 20,
                 tags: Annotated[Tags, Query()] = [],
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


@router.post("/reset", status_code=205, operation_id="reset")
async def reset():
    return None


@router.post("/reset-if-empty", responses={205: {"description": "Reset Content"}},
             operation_id="reset_if_empty")
async def reset_if_empty(response: Response) -> bool:
    response.status_code = 205
    response.headers["content-length"] = "11"
    return True


class Label(BaseModel):
    name: Annotated[str, Field(min_length=1, max_length=30)]


@router.post("/labels", operation_id="read_label")
@router.get("/labels", operation_id="find_label")
async def read_label(label: Annotated[Label, Form()]) -> Label:
    return label


@router.head("/labels", status_code=204, operation_id="probe_labels")
async def probe_labels():
    pass


@router.get("/schedule/{when}", operation_id="schedule")
async def schedule(when: Annotated[datetime, Path(strict=True)],
                   copies: Annotated[int | str, Query(validate_default=True)] = "1") -> tuple[datetime, int | str]:
    return when, copies


@asynccontextmanager
async def tenant(x_tenant: Annotated[str, Header()]):
    yield {"value": x_tenant}


type TenantGuard = Annotated[dict, Depends(tenant, max_concurrency=1)]


class TenantCheck(BaseModel):
    value: str
    same: bool


@router.get("/dependency", operation_id="dependency")
async def dependency(a: Annotated[TenantGuard, "Current tenant"], b: TenantGuard) -> TenantCheck:
    return TenantCheck(value=a["value"], same=a is b)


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
