"""The same two HTTP operations as examples/starter, expressed in FastAPI."""
from typing import Annotated

from fastapi import FastAPI, Path
from pydantic import BaseModel, Field

app = FastAPI(title="Print shop", version="1.0.0")


class QuoteRequest(BaseModel):
    copies: Annotated[int, Field(strict=True, ge=1, le=100)]


class Quote(BaseModel):
    total_cents: int
    currency: str


@app.get("/runs/{id}")
async def run_number(id: Annotated[int, Path(ge=0, le=2**64 - 1)]) -> int:
    return id


@app.post("/quotes")
async def quote(order: QuoteRequest) -> Quote:
    return Quote(total_cents=order.copies * 450, currency="EUR")
