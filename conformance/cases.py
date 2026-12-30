"""Expected HTTP behavior; each case runs against two independent servers."""
from dataclasses import dataclass, field

ABSENT = object()


@dataclass(frozen=True)
class Expect:
    status: int
    json: object = ABSENT           # None is a JSON null, not an omitted check.
    loc: tuple | None = None        # Location in the validation error envelope.
    stream: bytes | None = None   # Keep delimiters and JSON scalar types exact.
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
    example: str | None = None     # Public print job shown on the comparison page.


def invalid(*loc):
    return Expect(422, loc=loc)


trace = {"x-trace": "front-desk"}
receipt = {"title": "Issue 4", "copies": 5}
job = {"displayName": "Issue 4", "sheets": [{"copies": 2}, {"copies": 3}], "internal_note": "draft"}
form = {"Content-Type": "application/x-www-form-urlencoded"}

json_lines = {"Content-Type": "application/jsonl"}
event_stream = {"Content-Type": "text/event-stream"}

CASES = [
    Case("decimal iterator yields strings", "GET", "/v1/prices/text",
         Expect(200, stream=b'"12.34"\n"5.60"\n', headers=json_lines)),
    Case("decimal iterable yields numbers", "GET", "/v1/prices/numbers",
         Expect(200, stream=b'12.34\n5.6\n', headers=json_lines)),
    Case("async iterator yields events", "GET", "/v1/events",
         Expect(200, stream=b"data: 1\n\ndata: 2\n\n", headers=event_stream)),
    Case("annotated iterator quotes IDs", "GET", "/v1/item-ids",
         Expect(200, stream=b'"1"\n"9007199254740993"\n', headers=json_lines)),
    Case("annotated events quote IDs", "GET", "/v1/item-events",
         Expect(200, stream=b'data: "1"\n\ndata: "9007199254740993"\n\n', headers=event_stream)),
    Case("regular stock lookup", "GET", "/v1/stock/paper", Expect(200, {"available": 5})),
    Case("stateless MCP rejects GET", "GET", "/mcp", Expect(405)),
    Case("MCP disallowed browser origin", "POST", "/mcp", Expect(403),
         body={"jsonrpc": "2.0", "id": 1, "method": "tools/list"},
         headers={"Origin": "https://other.example", "Accept": "application/json, text/event-stream"}),
    Case("query defaults", "GET", "/v1/presses/7",
         Expect(200, {"id": 7, "limit": 20, "tags": [], "trace": "front-desk", "theme": None}), headers=trace),
    Case("list alias keeps duplicates and an empty value", "GET", "/v1/presses/7?tags=ink&tags=&tags=ink",
         Expect(200, {"id": 7, "limit": 20, "tags": ["ink", "", "ink"], "trace": "front-desk", "theme": None}),
         headers=trace),
    Case("query lists, plus decoding and cookies", "GET", "/v1/presses/7?tags=ink&tags=blue+paper&limit=2",
         Expect(200, {"id": 7, "limit": 2, "tags": ["ink", "blue paper"], "trace": "front-desk", "theme": "dark"}),
         headers={**trace, "Cookie": "unrelated=1; theme=dark"}),
    Case("required header", "GET", "/v1/presses/7", invalid("header", "x-trace")),
    Case("path type", "GET", "/v1/presses/not-a-number", invalid("path", "id"), headers=trace),
    Case("query bound", "GET", "/v1/presses/2?limit=101", invalid("query", "limit"), headers=trace),
    Case("public output excludes private input", "POST", "/v1/jobs", Expect(201, receipt), body=job),
    Case("integer count", "POST", "/v1/jobs", Expect(201, receipt),
         body={**job, "sheets": [{"copies": 5}]}, example="number"),
    Case("aliased key required", "POST", "/v1/jobs", invalid("body", "displayName"), body={"sheets": []}),
    Case("unknown input is forbidden", "POST", "/v1/jobs", invalid("body", "unexpected"), body={**job, "unexpected": 1}),
    Case("nested vector bounds", "POST", "/v1/jobs", invalid("body", "sheets", 1, "copies"),
         body={**job, "sheets": [{"copies": 7}, {"copies": 101}]}, example="limit"),
    Case("nested field required", "POST", "/v1/jobs", invalid("body", "sheets", 0, "copies"),
         body={**job, "sheets": [{}]}),
    Case("positional job", "POST", "/v1/jobs", invalid("body"),
         body=["Issue 4", [{"copies": 3}], None]),
    Case("positional sheet", "POST", "/v1/jobs", invalid("body", "sheets", 0),
         body={**job, "sheets": [[3]]}, example="array"),
    Case("malformed JSON", "POST", "/v1/jobs", Expect(422), raw='{"unfinished":', headers={"Content-Type": "application/json"}),
    Case("PATCH: absent", "PATCH", "/v1/jobs/7", Expect(200, "old name"), body={}),
    Case("PATCH: null", "PATCH", "/v1/jobs/7", Expect(200, None), body={"name": None}),
    Case("PATCH: value", "PATCH", "/v1/jobs/7", Expect(200, "new name"), body={"name": "new name"}),
    Case("no response body", "DELETE", "/v1/jobs/7", Expect(204, empty=True)),
    Case("declared reset", "POST", "/v1/reset", Expect(205, empty=True, headers={"Content-Length": "0"})),
    Case("dynamic reset replaces stale length", "POST", "/v1/reset-if-empty",
         Expect(205, empty=True, headers={"Content-Length": "0"})),
    Case("automatic HEAD keeps representation headers", "HEAD", "/v1/worker/42",
         Expect(200, empty=True, headers={"Content-Type": "application/json", "Content-Length": "9"})),
    Case("automatic HEAD validates path", "HEAD", "/v1/worker/no", Expect(422, empty=True)),
    Case("automatic HEAD enforces credentials", "HEAD", "/v1/credential-kind",
         Expect(401, empty=True, headers={"WWW-Authenticate": "Basic"})),
    Case("GET advertises HEAD", "POST", "/v1/worker/42", Expect(405, headers={"Allow": "GET, HEAD"})),
    Case("HEAD needs GET", "HEAD", "/v1/jobs", Expect(405, empty=True, headers={"Allow": "POST"})),
    Case("explicit HEAD skips GET form body", "HEAD", "/v1/labels", Expect(204, empty=True)),
    Case("numeric text selects integer", "GET", "/v1/schedule/2024-01-01T10:11:12?copies=1",
         Expect(200, ["2024-01-01T10:11:12", 1])),
    Case("text selects string", "GET", "/v1/schedule/2024-01-01T10:11:12?copies=all",
         Expect(200, ["2024-01-01T10:11:12", "all"])),
    Case("omitted query preserves string default", "GET", "/v1/schedule/2024-01-01T10:11:12",
         Expect(200, ["2024-01-01T10:11:12", "1"])),
    Case("strict datetime rejects bare date", "GET", "/v1/schedule/2024-01-01", invalid("path", "when")),
    Case("repeated dependency shares one resource", "GET", "/v1/dependency",
         Expect(200, {"value": "blue", "same": True}), headers={"x-tenant": "blue"}),
    Case("wrapped dependency alias ignores a query value", "GET", "/v1/dependency?a=red",
         Expect(200, {"value": "blue", "same": True}), headers={"x-tenant": "blue"}),
    Case("dependency requires tenant", "GET", "/v1/dependency", invalid("header", "x-tenant")),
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
         body={**job, "sheets": [{"copies": "5"}]}, python=Expect(201, receipt), example="quoted"),
    Case("wrong media type differs", "POST", "/v1/jobs", Expect(415),
         raw="{}", headers={"Content-Type": "text/plain"}, python=invalid("body"), example="content-type"),
]
