"""Expected HTTP behavior; each case runs against two independent servers."""
from dataclasses import dataclass, field

ABSENT = object()


@dataclass(frozen=True)
class Expect:
    status: int
    json: object = ABSENT           # None is a JSON null, not an omitted check.
    loc: tuple | None = None        # Location in the validation error envelope.
    empty: bool = False
    headers: dict = field(default_factory=dict)
    redirect_to: str | None = None  # Origin-relative destination after resolution.


@dataclass(frozen=True)
class Case:
    name: str
    method: str
    path: str
    expected: Expect
    body: object = ABSENT
    raw: str | None = None
    headers: dict = field(default_factory=dict)
    python: Expect | None = None    # Explicit migration difference, never a skipped test.


def invalid(*loc):
    return Expect(422, loc=loc)


trace = {"x-trace": "front-desk"}
receipt = {"title": "Issue 4", "copies": 5}
job = {"displayName": "Issue 4", "sheets": [{"copies": 2}, {"copies": 3}], "internal_note": "draft"}
form = {"Content-Type": "application/x-www-form-urlencoded"}

CASES = [
    Case("query defaults", "GET", "/v1/presses/7",
         Expect(200, {"id": 7, "limit": 20, "tags": [], "trace": "front-desk", "theme": None}), headers=trace),
    Case("query lists, plus decoding and cookies", "GET", "/v1/presses/7?tags=ink&tags=blue+paper&limit=2",
         Expect(200, {"id": 7, "limit": 2, "tags": ["ink", "blue paper"], "trace": "front-desk", "theme": "dark"}),
         headers={**trace, "Cookie": "unrelated=1; theme=dark"}),
    Case("required header", "GET", "/v1/presses/7", invalid("header", "x-trace")),
    Case("path type", "GET", "/v1/presses/not-a-number", invalid("path", "id"), headers=trace),
    Case("query bound", "GET", "/v1/presses/2?limit=101", invalid("query", "limit"), headers=trace),
    Case("public output excludes private input", "POST", "/v1/jobs", Expect(201, receipt), body=job),
    Case("aliased key required", "POST", "/v1/jobs", invalid("body", "displayName"), body={"sheets": []}),
    Case("unknown input is forbidden", "POST", "/v1/jobs", invalid("body", "unexpected"), body={**job, "unexpected": 1}),
    Case("nested vector bounds", "POST", "/v1/jobs", invalid("body", "sheets", 1, "copies"),
         body={**job, "sheets": [{"copies": 7}, {"copies": 101}]}),
    Case("nested field required", "POST", "/v1/jobs", invalid("body", "sheets", 0, "copies"),
         body={**job, "sheets": [{}]}),
    Case("positional job", "POST", "/v1/jobs", invalid("body"),
         body=["Issue 4", [{"copies": 3}], None]),
    Case("positional sheet", "POST", "/v1/jobs", invalid("body", "sheets", 0),
         body={**job, "sheets": [[3]]}),
    Case("malformed JSON", "POST", "/v1/jobs", Expect(422), raw='{"unfinished":', headers={"Content-Type": "application/json"}),
    Case("PATCH: absent", "PATCH", "/v1/jobs/7", Expect(200, "old name"), body={}),
    Case("PATCH: null", "PATCH", "/v1/jobs/7", Expect(200, None), body={"name": None}),
    Case("PATCH: value", "PATCH", "/v1/jobs/7", Expect(200, "new name"), body={"name": "new name"}),
    Case("no response body", "DELETE", "/v1/jobs/7", Expect(204, empty=True)),
    Case("form decoding", "POST", "/v1/labels", Expect(200, {"name": "café label"}), raw="name=caf%C3%A9+label", headers=form),
    Case("form length bound", "POST", "/v1/labels", invalid("body", "name"), raw="name=" + "x" * 31, headers=form),
    Case("GET form reads body even when query has the same field", "GET", "/v1/labels?name=query",
         Expect(200, {"name": "body"}), raw="name=body", headers=form),
    Case("GET form rejects a query-only field", "GET", "/v1/labels?name=query", invalid("body", "name")),
    Case("decorator dependency satisfied", "GET", "/v1/preflight", Expect(204, empty=True), headers={"x-revision": "3"}),
    Case("decorator dependency missing", "GET", "/v1/preflight", invalid("header", "x-revision")),
    Case("credentials required", "GET", "/v1/credential-kind", Expect(401, headers={"WWW-Authenticate": "Basic"})),
    Case("credentials provided", "GET", "/v1/credential-kind", Expect(200, "basic"),
         headers={"Authorization": "Basic ZGVtbzpmaXh0dXJl"}),
    Case("sync handler runs off event loop", "GET", "/v1/worker/42", Expect(200, [42, True])),
    Case("sync extractor rejects before execution", "GET", "/v1/worker/no", invalid("path", "id")),
    Case("known route: preserve method on slash redirect", "POST", "/v1/jobs/?source=web",
         Expect(307, redirect_to="/v1/jobs?source=web"), body=job),
    Case("unmatched route", "GET", "/v1/not-here", Expect(404)),

    # The suites should fail if either side changes these policies. They are
    # application migration decisions: choose strict Pydantic types, or add an
    # explicit Rust compatibility deserializer/media-type policy at the boundary.
    Case("numeric string coercion differs", "POST", "/v1/jobs", invalid("body", "sheets", 0, "copies"),
         body={**job, "sheets": [{"copies": "5"}]}, python=Expect(201, receipt)),
    Case("wrong media type differs", "POST", "/v1/jobs", Expect(415),
         raw="{}", headers={"Content-Type": "text/plain"}, python=invalid("body")),
]
