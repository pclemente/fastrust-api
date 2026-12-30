"""Assert client-relevant OpenAPI properties without requiring identical component names."""
from urllib.parse import unquote


def resolve(doc, schema):
    while "$ref" in schema:
        ref = schema["$ref"]
        assert ref.startswith("#/"), f"Unexpected external schema reference: {ref}"
        schema = doc
        for part in unquote(ref[2:]).split("/"):
            schema = schema[part.replace("~1", "/").replace("~0", "~")]
    return schema


def check(doc, server):
    assert doc["openapi"].startswith("3.1.") and doc["info"]["title"] == "Conformance"
    assert "/mcp" not in doc["paths"]
    routes = {
        ("/prices/text", "get"): ("price_text", "200"),
        ("/prices/numbers", "get"): ("price_numbers", "200"),
        ("/events", "get"): ("events", "200"),
        ("/item-ids", "get"): ("item_ids", "200"),
        ("/item-events", "get"): ("item_events", "200"),
        ("/stock/{item}", "get"): ("stock", "200"),
        ("/presses/{id}", "get"): ("lookup", "200"),
        ("/jobs", "post"): ("create_job", "201"),
        ("/jobs/{id}", "patch"): ("rename_job", "200"),
        ("/jobs/{id}", "delete"): ("remove_job", "204"),
        ("/reset", "post"): ("reset", "205"),
        ("/reset-if-empty", "post"): ("reset_if_empty", "205"),
        ("/labels", "post"): ("read_label", "200"),
        ("/labels", "get"): ("find_label", "200"),
        ("/labels", "head"): ("probe_labels", "204"),
        ("/schedule/{when}", "get"): ("schedule", "200"),
        ("/dependency", "get"): ("dependency", "200"),
        ("/preflight", "get"): ("preflight", "204"),
        ("/credential-kind", "get"): ("credential_kind", "200"),
        ("/worker/{id}", "get"): ("worker", "200"),
    }
    actual = {(path.removeprefix("/v1"), verb) for path, verbs in doc["paths"].items()
              if path.startswith("/v1/") for verb in verbs}
    assert actual == routes.keys(), actual

    def op(path, verb):
        return doc["paths"]["/v1" + path][verb]

    for (path, verb), (name, status) in routes.items():
        operation = op(path, verb)
        assert operation["operationId"] == name and "printing" in operation["tags"], operation
        response = operation["responses"][status]
        if status in {"204", "205"}:
            assert "content" not in response, response

    # FastAPI emits itemSchema. FastRust keeps OpenAPI 3.1 valid with
    # a vendor extension and publishes the concrete JSON Lines scalar type.
    for path, content_type, scalar in [
        ("/prices/text", "application/jsonl", "string"),
        ("/prices/numbers", "application/jsonl", "number"),
        ("/events", "text/event-stream", "object"),
        ("/item-ids", "application/jsonl", "string"),
        ("/item-events", "text/event-stream", "object"),
    ]:
        media = op(path, "get")["responses"]["200"]["content"][content_type]
        if server == "python":
            item = resolve(doc, media["itemSchema"])
        else:
            item = resolve(doc, media["schema"]["x-item-schema"])
        # Bare Python annotations can omit the item type. Typed streams
        # must describe the serialized value in both documents.
        if server == "rust" or path not in {"/prices/text", "/prices/numbers"}:
            assert item["type"] == scalar, item
        if content_type == "text/event-stream":
            assert item["properties"]["data"]["type"] == "string", item
        if path == "/item-events":
            assert item["required"] == ["data"], item
            data = item["properties"]["data"]
            assert data["contentMediaType"] == "application/json", data
            assert resolve(doc, data["contentSchema"])["type"] == "string", data

    params = {(v["in"], v["name"]): v for v in op("/presses/{id}", "get")["parameters"]}
    assert params.keys() == {("path", "id"), ("header", "x-trace"), ("cookie", "theme"), ("query", "limit"), ("query", "tags")}
    assert params["path", "id"]["required"] and params["header", "x-trace"]["required"]
    assert not params["cookie", "theme"].get("required", False)
    limit = params["query", "limit"]["schema"]
    assert (limit["minimum"], limit["maximum"], limit["default"]) == (1, 100, 20)
    tags = params["query", "tags"]
    tag_list = resolve(doc, tags["schema"])
    assert not tags.get("required", False) and tags["schema"]["default"] == []
    assert tag_list["type"] == "array" and tag_list["items"]["type"] == "string"

    create = op("/jobs", "post")
    assert "422" in create["responses"]
    data = resolve(doc, create["requestBody"]["content"]["application/json"]["schema"])
    assert data["additionalProperties"] is False
    assert set(data["required"]) == {"displayName", "sheets"}
    sheet = resolve(doc, data["properties"]["sheets"]["items"])
    copies = sheet["properties"]["copies"]
    assert (copies["type"], copies["minimum"], copies["maximum"]) == ("integer", 1, 100)
    receipt = resolve(doc, create["responses"]["201"]["content"]["application/json"]["schema"])
    assert set(receipt["properties"]) == {"title", "copies"} and set(receipt["required"]) == {"title", "copies"}
    for verb in ("post", "get"):
        operation = op("/labels", verb)
        assert not operation.get("parameters") and operation["requestBody"]["required"]
        label = resolve(doc, operation["requestBody"]["content"]["application/x-www-form-urlencoded"]["schema"])
        assert label["required"] == ["name"] and label["properties"]["name"]["maxLength"] == 30
    preflight = op("/preflight", "get")
    assert any(p["name"] == "x-revision" and p["in"] == "header" and p["required"] for p in preflight["parameters"])
    credential = op("/credential-kind", "get")
    scheme_name, = credential["security"][0]
    scheme = doc["components"]["securitySchemes"][scheme_name]
    assert (scheme["type"], scheme["scheme"]) == ("http", "basic")
    worker = op("/worker/{id}", "get")["responses"]["200"]["content"]["application/json"]["schema"]
    assert [item["type"] for item in worker["prefixItems"]] == ["integer", "boolean"]
    dependency = op("/dependency", "get")
    assert "requestBody" not in dependency, dependency
    tenant, = dependency["parameters"]
    assert (tenant["in"], tenant["name"], tenant["required"]) == ("header", "x-tenant", True)
    schedule = {p["name"]: p for p in op("/schedule/{when}", "get")["parameters"]}
    assert schedule["when"]["in"] == "path" and schedule["when"]["required"]
    copies = schedule["copies"]
    assert copies["in"] == "query" and not copies.get("required", False)
    assert copies["schema"]["default"] == "1"
    choices = resolve(doc, copies["schema"])["anyOf"]
    assert {item["type"] for item in choices} == {"integer", "string"}
