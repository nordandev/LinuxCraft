// Made by Nordan
// Local MCP server over stdio. It lists catalog tasks and plans commands. It never runs a plan.
use crate::catalog::{Item, Mode, Page, Step, catalog, plan};
use crate::system::System;
use serde_json::{Map, Value, json};
use std::io::{self, BufRead, Read, Write};
use std::time::{Duration, Instant};

const VERSION: &str = "2026-07-28";
// Older clients open with an initialize handshake. The first entry is the newest.
const LEGACY_VERSIONS: [&str; 2] = ["2025-11-25", "2025-06-18"];
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CAPABILITIES_KEY: &str = "io.modelcontextprotocol/clientCapabilities";
const SERVER_KEY: &str = "io.modelcontextprotocol/serverInfo";

const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;
const UNSUPPORTED_VERSION: i32 = -32022;

const MAX_MESSAGE: usize = 64 * 1024;
const MAX_QUERY: usize = 200;
const MAX_IDS: usize = 50;
const MAX_ID: usize = 128;
const MAX_LIMIT: usize = 100;
const DEFAULT_LIMIT: usize = 50;
// Reading the catalog queries the package manager, so back-to-back calls share one snapshot.
const SNAPSHOT_AGE: Duration = Duration::from_secs(3);

const INSTRUCTIONS: &str = "Show the full plan to the user. When enabled, request_review opens a local terminal for apps and desktop switches. Only the local user can approve changes. A closed terminal does not verify success.";

pub(crate) fn run(checks: bool, review: bool) -> Result<(), String> {
    let mut server = Server::new(|| catalog(&System::detect()));
    server.checks = checks;
    server.review = review;
    match serve(
        &mut io::stdin().lock(),
        &mut io::stdout().lock(),
        &mut server,
    ) {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => Err(format!("MCP: {e}")),
        _ => Ok(()),
    }
}

enum Frame {
    End,
    Message(Vec<u8>),
    TooLarge,
}

fn read_frame(input: &mut impl BufRead) -> io::Result<Frame> {
    let mut line = Vec::new();
    let count = input
        .by_ref()
        .take(MAX_MESSAGE as u64 + 1)
        .read_until(b'\n', &mut line)?;
    if count == 0 {
        return Ok(Frame::End);
    }
    if line.last() == Some(&b'\n') {
        line.pop();
    } else if line.len() > MAX_MESSAGE {
        input.skip_until(b'\n')?;
        return Ok(Frame::TooLarge);
    }
    Ok(Frame::Message(line))
}

fn serve<F: FnMut() -> Vec<Item>>(
    input: &mut impl BufRead,
    output: &mut impl Write,
    server: &mut Server<F>,
) -> io::Result<()> {
    loop {
        let reply = match read_frame(input)? {
            Frame::End => return Ok(()),
            Frame::TooLarge => Some(failure(
                None,
                fault(INVALID_REQUEST, "The message is larger than 64 KiB."),
            )),
            Frame::Message(line) if line.trim_ascii().is_empty() => None,
            Frame::Message(line) => server.handle(&line),
        };
        if let Some(reply) = reply {
            let mut line = serde_json::to_vec(&reply)?;
            line.push(b'\n');
            output.write_all(&line)?;
            output.flush()?;
        }
    }
}

fn fault(code: i32, message: &str) -> Value {
    json!({ "code": code, "message": message })
}

// MCP omits the ID when it could not be read. It does not allow null.
fn failure(id: Option<&Value>, error: Value) -> Value {
    let mut reply = json!({ "jsonrpc": "2.0", "error": error });
    if let Some(id) = id {
        reply["id"] = id.clone();
    }
    reply
}

fn server_info() -> Value {
    json!({
        "name": "linuxcraft",
        "title": "LinuxCraft",
        "version": env!("CARGO_PKG_VERSION"),
    })
}

struct Server<F> {
    load: F,
    snapshot: Option<(Instant, Vec<Item>)>,
    initialized: bool,
    checks: bool,
    review: bool,
}

impl<F: FnMut() -> Vec<Item>> Server<F> {
    fn new(load: F) -> Self {
        Self {
            load,
            snapshot: None,
            initialized: false,
            checks: false,
            review: false,
        }
    }

    fn items(&mut self) -> &[Item] {
        let fresh = self
            .snapshot
            .as_ref()
            .is_some_and(|(time, _)| time.elapsed() < SNAPSHOT_AGE);
        if !fresh {
            let items = (self.load)();
            self.snapshot = Some((Instant::now(), items));
        }
        self.snapshot
            .as_ref()
            .map(|(_, items)| items.as_slice())
            .unwrap_or_default()
    }

    fn handle(&mut self, line: &[u8]) -> Option<Value> {
        let Ok(message) = serde_json::from_slice::<Value>(line) else {
            return Some(failure(None, fault(PARSE_ERROR, "Invalid JSON.")));
        };
        let Some(message) = message.as_object() else {
            return Some(failure(
                None,
                fault(INVALID_REQUEST, "Send one JSON-RPC object per line."),
            ));
        };
        let id = message
            .get("id")
            .filter(|id| id.is_string() || id.is_i64() || id.is_u64());
        let method = message.get("method").and_then(Value::as_str);
        // This server sends no requests, so a response needs no reply.
        if method.is_none() && (message.contains_key("result") || message.contains_key("error")) {
            return None;
        }
        let valid = message.get("jsonrpc").and_then(Value::as_str) == Some("2.0")
            && id.is_some() == message.contains_key("id");
        let Some(method) = method.filter(|_| valid) else {
            return Some(failure(
                id,
                fault(INVALID_REQUEST, "Invalid JSON-RPC 2.0 request."),
            ));
        };
        // Requests finish in order, so notifications need no action.
        let id = id?;
        let empty = Map::new();
        let result = match message.get("params") {
            None => self.dispatch(method, &empty),
            Some(Value::Object(params)) => self.dispatch(method, params),
            Some(_) => Err(fault(INVALID_PARAMS, "Params must be an object.")),
        };
        Some(match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(error) => failure(Some(id), error),
        })
    }

    fn dispatch(&mut self, method: &str, params: &Map<String, Value>) -> Result<Value, Value> {
        let meta = params.get("_meta").and_then(Value::as_object);
        let version = meta.and_then(|meta| meta.get(VERSION_KEY));
        if version.is_none()
            && method != "server/discover"
            && (self.initialized || matches!(method, "initialize" | "ping"))
        {
            return self.dispatch_legacy(method, params);
        }
        let Some(version) = version.and_then(Value::as_str) else {
            return Err(fault(
                INVALID_PARAMS,
                "The request metadata needs a protocol version.",
            ));
        };
        if version != VERSION {
            return Err(json!({
                "code": UNSUPPORTED_VERSION,
                "message": "Unsupported protocol version",
                "data": { "supported": [VERSION], "requested": version },
            }));
        }
        if !meta
            .and_then(|meta| meta.get(CAPABILITIES_KEY))
            .is_some_and(Value::is_object)
        {
            return Err(fault(
                INVALID_PARAMS,
                "The request metadata needs client capabilities.",
            ));
        }
        let mut result = match method {
            "server/discover" => json!({
                "supportedVersions": [VERSION],
                "capabilities": { "tools": {} },
                "instructions": INSTRUCTIONS,
            }),
            "tools/list" => list_tools(params, self.checks, self.review)?,
            "tools/call" => self.call(params)?,
            _ => return Err(fault(METHOD_NOT_FOUND, "Method not found.")),
        };
        if method != "tools/call" {
            result["ttlMs"] = json!(3_600_000);
            result["cacheScope"] = json!("public");
        }
        result["resultType"] = json!("complete");
        result["_meta"] = json!({ SERVER_KEY: server_info() });
        Ok(result)
    }

    fn dispatch_legacy(
        &mut self,
        method: &str,
        params: &Map<String, Value>,
    ) -> Result<Value, Value> {
        match method {
            "initialize" => {
                let requested = params
                    .get("protocolVersion")
                    .and_then(Value::as_str)
                    .ok_or_else(|| fault(INVALID_PARAMS, "A protocol version is required."))?;
                let version = LEGACY_VERSIONS
                    .into_iter()
                    .find(|version| *version == requested)
                    .unwrap_or(LEGACY_VERSIONS[0]);
                self.initialized = true;
                Ok(json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {} },
                    "serverInfo": server_info(),
                    "instructions": INSTRUCTIONS,
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => list_tools(params, self.checks, self.review),
            "tools/call" => self.call(params),
            _ => Err(fault(METHOD_NOT_FOUND, "Method not found.")),
        }
    }

    fn call(&mut self, params: &Map<String, Value>) -> Result<Value, Value> {
        let empty = Map::new();
        let args = match params.get("arguments") {
            None | Some(Value::Null) => &empty,
            Some(Value::Object(args)) => args,
            Some(_) => return Err(fault(INVALID_PARAMS, "Arguments must be an object.")),
        };
        let result = match params.get("name").and_then(Value::as_str) {
            Some("list_catalog") => ListQuery::parse(args).map(|query| query.run(self.items())),
            Some("plan") => plan_ids(args).and_then(|ids| plan_tasks(self.items(), &ids)),
            Some("run_check") if self.checks => run_check(args),
            Some("request_review") if self.review => plan_ids(args).and_then(|ids| {
                let steps = reviewable(self.items(), &ids)?;
                let message = crate::gui::review_terminal(&ids, &steps, true)?;
                Ok(json!({"result":message,"verified":false}))
            }),
            Some(_) => return Err(fault(INVALID_PARAMS, "Unknown tool.")),
            None => return Err(fault(INVALID_PARAMS, "A tool name is required.")),
        };
        Ok(match result {
            Ok(data) => json!({
                "content": [{ "type": "text", "text": data.to_string() }],
                "structuredContent": data,
                "isError": false,
            }),
            Err(message) => json!({
                "content": [{ "type": "text", "text": message }],
                "isError": true,
            }),
        })
    }
}

const CHECKS: [&str; 3] = ["memory", "cpu", "boot"];

fn run_check(args: &Map<String, Value>) -> Result<Value, String> {
    allow_only(args, &["id"])?;
    let id = args.get("id").and_then(Value::as_str).unwrap_or_default();
    let (program, args) = match id {
        "memory" => ("free", vec!["-h"]),
        "cpu" => ("lscpu", vec![]),
        "boot" => ("systemd-analyze", vec!["time"]),
        _ => return Err("Choose memory, cpu or boot.".into()),
    };
    let step = Step {
        program,
        args,
        mode: Mode::Inspect,
    };
    let output = crate::cli::inspect(&step)?;
    Ok(json!({"id":id, "output":output}))
}

pub(crate) fn reviewable(items: &[Item], ids: &[&str]) -> Result<Vec<Step>, String> {
    if !ids.iter().all(|id| {
        items.iter().any(|item| {
            item.id == *id
                && (item.page == Page::Apps
                    || (item.page == Page::Tweaks
                        && item.step.mode == Mode::Tweak
                        && matches!(item.step.args.last(), Some(&"true" | &"false"))))
        })
    }) {
        return Err(
            "Only catalog apps and desktop switches can be submitted for local review.".into(),
        );
    }
    plan(items, ids)
}

fn list_tools(params: &Map<String, Value>, checks: bool, review: bool) -> Result<Value, Value> {
    if params.get("cursor").is_some_and(|cursor| !cursor.is_null()) {
        return Err(fault(INVALID_PARAMS, "Unknown cursor."));
    }
    let list = json!({
        "query": {
            "type": "string",
            "maxLength": MAX_QUERY,
            "description": "Search terms. A task must match all of them.",
        },
        "page": { "type": "string", "enum": Page::ALL.map(page_id) },
        "offset": { "type": "integer", "minimum": 0, "default": 0 },
        "limit": {
            "type": "integer",
            "minimum": 1,
            "maximum": MAX_LIMIT,
            "default": DEFAULT_LIMIT,
        },
    });
    let ids = json!({
        "ids": {
            "type": "array",
            "items": { "type": "string", "maxLength": MAX_ID },
            "minItems": 1,
            "maxItems": MAX_IDS,
            "description": "Task IDs from list_catalog.",
        },
    });
    let mut tools = vec![
        tool(
            "list_catalog",
            "List LinuxCraft tasks",
            "List the apps, settings, updates and checks available on this computer. Returns task IDs for the plan tool. Changes nothing.",
            list,
            &[],
        ),
        tool(
            "plan",
            "Plan LinuxCraft tasks",
            "Return the exact commands for the chosen tasks so the user can review them. Does not run them.",
            ids.clone(),
            &["ids"],
        ),
    ];
    if checks {
        tools.push(tool(
            "run_check",
            "Run a local system check",
            "Read memory usage, CPU information or startup time.",
            json!({"id":{"type":"string","enum":CHECKS}}),
            &["id"],
        ));
    }
    if review {
        let mut request = tool(
            "request_review",
            "Request local approval",
            "Open a terminal to review catalog app installations or desktop switches. Only the local user can confirm. Wait for the terminal to close.",
            ids,
            &["ids"],
        );
        request["annotations"] = json!({"readOnlyHint":false,"openWorldHint":true});
        tools.push(request);
    }
    Ok(json!({"tools":tools}))
}

fn tool(name: &str, title: &str, description: &str, input: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": input,
            "required": required,
            "additionalProperties": false,
        },
        "annotations": { "readOnlyHint": true, "openWorldHint": false },
    })
}

fn page_id(page: Page) -> String {
    format!("{page:?}").to_lowercase()
}

fn task(item: &Item) -> Value {
    json!({
        "id": item.id,
        "title": item.title,
        "detail": item.risk_detail(),
        "highRisk": item.high_risk(),
        "page": page_id(item.page),
        "group": item.group,
        "installed": item.installed,
        "changesSystem": changes_system(&item.step),
    })
}

fn changes_system(step: &Step) -> bool {
    step.mode != Mode::Inspect
}

fn allow_only(args: &Map<String, Value>, names: &[&str]) -> Result<(), String> {
    if args.keys().all(|key| names.contains(&key.as_str())) {
        Ok(())
    } else {
        Err(format!("Use only these arguments: {}.", names.join(", ")))
    }
}

struct ListQuery<'a> {
    text: &'a str,
    page: Option<Page>,
    offset: usize,
    limit: usize,
}

impl<'a> ListQuery<'a> {
    fn parse(args: &'a Map<String, Value>) -> Result<Self, String> {
        allow_only(args, &["query", "page", "offset", "limit"])?;
        let text = match args.get("query") {
            None => "",
            Some(value) => value
                .as_str()
                .filter(|text| text.chars().count() <= MAX_QUERY)
                .ok_or_else(|| format!("Query must be text of up to {MAX_QUERY} characters."))?,
        };
        let page = match args.get("page") {
            None => None,
            Some(value) => Some(
                Page::ALL
                    .into_iter()
                    .find(|page| value.as_str() == Some(page_id(*page).as_str()))
                    .ok_or_else(|| {
                        format!("Page must be one of {}.", Page::ALL.map(page_id).join(", "))
                    })?,
            ),
        };
        let number = |key: &str, default: usize| match args.get(key) {
            None => Some(default),
            Some(value) => value.as_u64().and_then(|n| usize::try_from(n).ok()),
        };
        Ok(Self {
            text,
            page,
            offset: number("offset", 0).ok_or("Offset must be a whole number from 0.")?,
            limit: number("limit", DEFAULT_LIMIT)
                .filter(|limit| (1..=MAX_LIMIT).contains(limit))
                .ok_or_else(|| format!("Limit must be a whole number from 1 to {MAX_LIMIT}."))?,
        })
    }

    fn run(&self, items: &[Item]) -> Value {
        let found: Vec<_> = items
            .iter()
            .filter(|item| self.page.is_none_or(|page| item.page == page))
            .filter(|item| item.matches(self.text))
            .collect();
        let tasks: Vec<_> = found
            .iter()
            .skip(self.offset)
            .take(self.limit)
            .map(|item| task(item))
            .collect();
        let next = self.offset.saturating_add(tasks.len());
        let mut data = json!({ "total": found.len(), "tasks": tasks });
        if next < found.len() {
            data["nextOffset"] = json!(next);
        }
        data
    }
}

fn plan_ids(args: &Map<String, Value>) -> Result<Vec<&str>, String> {
    allow_only(args, &["ids"])?;
    args.get("ids")
        .and_then(Value::as_array)
        .filter(|ids| (1..=MAX_IDS).contains(&ids.len()))
        .and_then(|ids| {
            ids.iter()
                .map(|id| id.as_str().filter(|id| id.chars().count() <= MAX_ID))
                .collect()
        })
        .ok_or_else(|| {
            format!("Ids must hold 1 to {MAX_IDS} task IDs of up to {MAX_ID} characters.")
        })
}

fn plan_tasks(items: &[Item], ids: &[&str]) -> Result<Value, String> {
    let steps: Vec<_> = plan(items, ids)?
        .iter()
        .map(|step| json!({ "command": step.line(), "changesSystem": changes_system(step) }))
        .collect();
    let tasks: Vec<_> = items
        .iter()
        .filter(|item| ids.contains(&item.id))
        .map(task)
        .collect();
    Ok(json!({
        "executed": false,
        "steps": steps,
        "tasks": tasks,
        // Every ID matched the catalog, so this line holds no caller-supplied text.
        "runAfterReview": format!("linuxcraft run {}", ids.join(" ")),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn item(
        id: &'static str,
        page: Page,
        installed: bool,
        mode: Mode,
        args: &[&'static str],
    ) -> Item {
        Item {
            id,
            page,
            group: "Test",
            title: id,
            detail: format!("Detail of {id}"),
            installed,
            step: Step {
                mode,
                // The name does not exist, so an accidental run would fail.
                program: "linuxcraft-test-missing",
                args: args.to_vec(),
            },
        }
    }

    fn tasks() -> Vec<Item> {
        use Mode::{Inspect, Interactive};
        vec![
            item("firefox", Page::Apps, false, Interactive, &["add", "ff"]),
            item("ripgrep", Page::Apps, false, Interactive, &["add", "rg"]),
            item("git", Page::Apps, true, Interactive, &["add", "git"]),
            item("space", Page::Storage, false, Inspect, &["-h"]),
        ]
    }

    fn server() -> Server<fn() -> Vec<Item>> {
        Server::new(tasks as fn() -> Vec<Item>)
    }

    fn send(server: &mut Server<fn() -> Vec<Item>>, message: Value) -> Value {
        server.handle(message.to_string().as_bytes()).unwrap()
    }

    fn request(method: &str, mut params: Value) -> Value {
        params["_meta"] = json!({ VERSION_KEY: VERSION, CAPABILITIES_KEY: {} });
        json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params })
    }

    fn call(name: &str, arguments: Value) -> Value {
        let params = json!({ "name": name, "arguments": arguments });
        send(&mut server(), request("tools/call", params))
    }

    #[test]
    fn review_is_opt_in_and_limited_to_app_and_desktop_choices() {
        let mut s = server();
        let args = json!({"name":"request_review","arguments":{"ids":["firefox"]}});
        assert!(s.call(args.as_object().unwrap()).is_err());
        assert!(reviewable(&tasks(), &["firefox"]).is_ok());
        for id in [
            "space",
            "run",
            "custom-command",
            "ssh-setup",
            "journal-rotate",
            "--help",
        ] {
            assert!(reviewable(&tasks(), &["firefox", id]).is_err());
        }
        let response = list_tools(&Map::new(), false, true).unwrap();
        assert_eq!(response["tools"][2]["annotations"]["readOnlyHint"], false);
    }

    #[test]
    fn checks_require_opt_in_and_reject_arbitrary_commands() {
        let mut s = server();
        let mut params = json!({"name":"run_check","arguments":{"id":"memory"}});
        assert!(s.call(params.as_object().unwrap()).is_err());
        s.checks = true;
        for invalid in [
            json!({"id":"upgrade"}),
            json!({"id":"memory","args":["-a"]}),
            json!({"id":"/bin/sh"}),
        ] {
            params["arguments"] = invalid;
            assert_eq!(
                s.call(params.as_object().unwrap()).unwrap()["isError"],
                true
            );
        }
    }

    #[test]
    fn discovers_the_server_and_its_read_only_tools() {
        let reply = send(&mut server(), request("server/discover", json!({})));
        assert_eq!(reply["id"], 7);
        let result = &reply["result"];
        assert_eq!(result["supportedVersions"], json!([VERSION]));
        assert_eq!(result["capabilities"], json!({ "tools": {} }));
        assert_eq!(result["resultType"], "complete");
        assert_eq!(result["cacheScope"], "public");
        assert!(result["ttlMs"].is_u64());
        assert_eq!(result["_meta"][SERVER_KEY]["name"], "linuxcraft");

        let reply = send(&mut server(), request("tools/list", json!({})));
        let tools = reply["result"]["tools"].as_array().unwrap();
        let names: Vec<_> = tools.iter().map(|tool| &tool["name"]).collect();
        assert_eq!(names, ["list_catalog", "plan"]);
        for tool in tools {
            assert_eq!(tool["annotations"]["readOnlyHint"], true);
            assert_eq!(tool["inputSchema"]["additionalProperties"], false);
        }
    }

    #[test]
    fn checks_request_metadata() {
        let mut server = server();
        for method in ["server/discover", "tools/list", "tools/call"] {
            let reply = send(
                &mut server,
                json!({ "jsonrpc": "2.0", "id": 1, "method": method }),
            );
            assert_eq!(reply["error"]["code"], INVALID_PARAMS, "{method}");
        }
        let mut message = request("tools/list", json!({}));
        message["params"]["_meta"] = json!({ VERSION_KEY: VERSION });
        assert_eq!(send(&mut server, message)["error"]["code"], INVALID_PARAMS);

        let mut message = request("server/discover", json!({}));
        message["params"]["_meta"][VERSION_KEY] = json!("1900-01-01");
        let reply = send(&mut server, message);
        let error = &reply["error"];
        assert_eq!(error["code"], UNSUPPORTED_VERSION);
        assert_eq!(
            error["data"],
            json!({ "supported": [VERSION], "requested": "1900-01-01" })
        );
    }

    #[test]
    fn supports_the_older_handshake() {
        for (requested, expected) in [
            ("2025-06-18", "2025-06-18"),
            ("2025-11-25", "2025-11-25"),
            ("2024-11-05", "2025-11-25"),
        ] {
            let mut server = server();
            let reply = send(
                &mut server,
                json!({ "jsonrpc": "2.0", "id": "a", "method": "initialize", "params": {
                    "protocolVersion": requested,
                    "capabilities": {},
                    "clientInfo": { "name": "test", "version": "1" },
                } }),
            );
            assert_eq!(reply["id"], "a");
            assert_eq!(reply["result"]["protocolVersion"], expected);
            let note = br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
            assert!(server.handle(note).is_none());
            let reply = send(
                &mut server,
                json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
            );
            assert_eq!(reply["result"]["tools"].as_array().unwrap().len(), 2);
            assert!(reply["result"].get("resultType").is_none());
            let reply = send(
                &mut server,
                json!({ "jsonrpc": "2.0", "id": 3, "method": "ping" }),
            );
            assert_eq!(reply["result"], json!({}));
        }
    }

    #[test]
    fn filters_and_pages_the_catalog() {
        let list = |args| call("list_catalog", args)["result"]["structuredContent"].clone();
        let all = list(json!({}));
        assert_eq!(all["total"], 4);
        assert!(all.get("nextOffset").is_none());

        let first = list(json!({ "page": "apps", "limit": 2 }));
        assert_eq!(first["total"], 3);
        assert_eq!(first["tasks"].as_array().unwrap().len(), 2);
        assert_eq!(first["nextOffset"], 2);
        let last = list(json!({ "page": "apps", "limit": 2, "offset": 2 }));
        assert_eq!(last["tasks"][0]["id"], "git");
        assert_eq!(last["tasks"][0]["installed"], true);
        assert!(last.get("nextOffset").is_none());

        assert_eq!(list(json!({ "offset": u64::MAX }))["tasks"], json!([]));
        assert_eq!(list(json!({ "query": "SPACE detail" }))["total"], 1);
    }

    #[test]
    fn plans_commands_without_running_them() {
        let reply = call(
            "plan",
            json!({ "ids": ["firefox", "ripgrep", "git", "space"] }),
        );
        let result = &reply["result"];
        assert_eq!(result["isError"], false);
        let data = &result["structuredContent"];
        assert_eq!(data["executed"], false);
        assert_eq!(
            data["steps"],
            json!([
                { "command": "linuxcraft-test-missing -h", "changesSystem": false },
                { "command": "linuxcraft-test-missing add ff rg", "changesSystem": true },
            ])
        );
        assert_eq!(data["tasks"].as_array().unwrap().len(), 4);
        assert_eq!(
            data["runAfterReview"],
            "linuxcraft run firefox ripgrep git space"
        );
        let text = result["content"][0]["text"].as_str().unwrap();
        assert_eq!(&serde_json::from_str::<Value>(text).unwrap(), data);
    }

    #[test]
    fn rejects_invalid_tool_input() {
        for (name, args) in [
            ("list_catalog", json!({ "query": 1 })),
            (
                "list_catalog",
                json!({ "query": "a".repeat(MAX_QUERY + 1) }),
            ),
            ("list_catalog", json!({ "page": "settings" })),
            ("list_catalog", json!({ "limit": 0 })),
            ("list_catalog", json!({ "limit": MAX_LIMIT + 1 })),
            ("list_catalog", json!({ "offset": -1 })),
            ("list_catalog", json!({ "command": "id" })),
            ("plan", json!({})),
            ("plan", json!({ "ids": [] })),
            ("plan", json!({ "ids": [1] })),
            ("plan", json!({ "ids": "firefox" })),
            ("plan", json!({ "ids": vec!["firefox"; MAX_IDS + 1] })),
            ("plan", json!({ "ids": ["a".repeat(MAX_ID + 1)] })),
            ("plan", json!({ "ids": ["firefox; id"] })),
            ("plan", json!({ "ids": ["firefox", "--help"] })),
            ("plan", json!({ "ids": ["git"] })),
            ("plan", json!({ "ids": ["firefox"], "run": true })),
        ] {
            let reply = call(name, args.clone());
            assert_eq!(reply["result"]["isError"], true, "{name} {args}");
            assert!(reply["result"].get("structuredContent").is_none());
        }
        assert_eq!(call("run", json!({}))["error"]["code"], INVALID_PARAMS);
        assert_eq!(call("plan", json!([]))["error"]["code"], INVALID_PARAMS);
    }

    #[test]
    fn rejects_malformed_messages() {
        let mut server = server();
        for (line, code) in [
            ("{", PARSE_ERROR),
            ("[]", INVALID_REQUEST),
            (
                r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#,
                INVALID_REQUEST,
            ),
            (
                r#"{"jsonrpc":"2.0","id":1.5,"method":"ping"}"#,
                INVALID_REQUEST,
            ),
            (
                r#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#,
                INVALID_REQUEST,
            ),
            (r#"{"jsonrpc":"2.0","id":1}"#, INVALID_REQUEST),
            (
                r#"{"jsonrpc":"2.0","id":1,"method":"ping","params":[]}"#,
                INVALID_PARAMS,
            ),
        ] {
            let reply = server.handle(line.as_bytes()).unwrap();
            assert_eq!(reply["error"]["code"], code, "{line}");
            assert_ne!(reply.get("id"), Some(&Value::Null), "{line}");
        }
        for line in [
            r#"{"jsonrpc":"2.0","method":"tools/call"}"#,
            r#"{"jsonrpc":"2.0","id":1,"result":{}}"#,
        ] {
            assert!(server.handle(line.as_bytes()).is_none(), "{line}");
        }
        let reply = send(&mut server, request("resources/list", json!({})));
        assert_eq!(reply["error"]["code"], METHOD_NOT_FOUND);
    }

    #[test]
    fn bounds_messages_and_recovers_after_an_oversized_one() {
        let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        let largest = format!("{ping}{}", " ".repeat(MAX_MESSAGE - ping.len()));
        let oversized = format!("{ping}{}", " ".repeat(MAX_MESSAGE * 2));
        // The last message ends at EOF without a newline.
        let input = format!("{largest}\n{oversized}\n\r\n{ping}");
        let mut output = Vec::new();
        serve(&mut input.as_bytes(), &mut output, &mut server()).unwrap();
        let replies: Vec<Value> = std::str::from_utf8(&output)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(replies.len(), 3);
        assert_eq!(replies[0]["result"], json!({}));
        assert_eq!(replies[1]["error"]["code"], INVALID_REQUEST);
        assert!(replies[1].get("id").is_none());
        assert_eq!(replies[2]["result"], json!({}));
        assert!(output.ends_with(b"\n"));
    }

    #[test]
    fn reads_the_system_only_for_valid_calls_and_reuses_the_snapshot() {
        let loads = Cell::new(0);
        let mut server = Server::new(|| {
            loads.set(loads.get() + 1);
            tasks()
        });
        let mut send = |message: Value| server.handle(message.to_string().as_bytes());
        send(request("server/discover", json!({})));
        send(request("tools/list", json!({})));
        send(request(
            "tools/call",
            json!({ "name": "plan", "arguments": { "ids": [] } }),
        ));
        assert_eq!(loads.get(), 0);
        for _ in 0..2 {
            send(request("tools/call", json!({ "name": "list_catalog" })));
        }
        assert_eq!(loads.get(), 1);
    }
}
