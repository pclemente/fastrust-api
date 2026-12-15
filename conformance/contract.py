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


def check(doc):
    assert doc["openapi"].startswith("3.1.") and doc["info"]["title"] == "Conformance"
    routes = {
        ("/presses/{id}", "get"): ("lookup", "200"),
        ("/jobs", "post"): ("create_job", "201"),
        ("/jobs/{id}", "patch"): ("rename_job", "200"),
        ("/jobs/{id}", "delete"): ("remove_job", "204"),
        ("/labels", "post"): ("read_label", "200"),
        ("/labels", "get"): ("find_label", "200"),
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
        if status == "204":
            assert "content" not in response, response

    params = {(v["in"], v["name"]): v for v in op("/presses/{id}", "get")["parameters"]}
    assert params.keys() == {("path", "id"), ("header", "x-trace"), ("cookie", "theme"), ("query", "limit"), ("query", "tags")}
    assert params["path", "id"]["required"] and params["header", "x-trace"]["required"]
    assert not params["cookie", "theme"].get("required", False)
    limit = params["query", "limit"]["schema"]
    assert (limit["minimum"], limit["maximum"], limit["default"]) == (1, 100, 20)
    assert params["query", "tags"]["schema"]["items"]["type"] == "string"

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
