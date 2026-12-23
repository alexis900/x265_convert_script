use std::env;
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use x265_convert_script::hooks::{self, HookConfig};
use x265_convert_script::trash_api;
use x265_convert_script::{
    config::Config,
    control_api, health, history, http_util, paths, sse, stats, status_data,
    status_options::{self, Options},
    upload, web_assets, web_dist,
};

fn main() {
    if env::args().any(|arg| arg == "-h" || arg == "--help") {
        status_options::print_help();
        return;
    }
    let options = Arc::new(status_options::parse_options());
    let hook_config = Arc::new(HookConfig {
        token: options.hook_token.clone(),
        plugins: options.plugins.clone(),
        map_paths: options.map_paths.clone(),
        converter_bin: options.converter_bin.clone(),
        converter_log: options.converter_log.clone(),
    });
    let listener = match TcpListener::bind(&options.bind) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("Could not bind {}: {error}", options.bind);
            std::process::exit(1);
        }
    };
    println!("Status server listening on http://{}", options.bind);
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let options = options.clone();
                let hook_config = hook_config.clone();
                std::thread::spawn(move || {
                    let _ = handle_connection(stream, &options, &hook_config);
                });
            }
            Err(error) => eprintln!("Connection error: {error}"),
        }
    }
}

fn handle_connection(
    mut stream: TcpStream,
    options: &Options,
    hook_config: &HookConfig,
) -> std::io::Result<()> {
    let Some(head) = http_util::read_head(&mut stream) else {
        return Ok(());
    };
    if head.method == "POST" && (head.path == "/upload" || head.path == "/api/upload") {
        let (code, body) = upload::receive(&mut stream, &head, hook_config);
        return http_util::write_response(
            &mut stream,
            web_assets::status_text(code),
            "application/json; charset=utf-8",
            &body,
        );
    }
    let Some(request) = http_util::read_request_with_head(&mut stream, head) else {
        return Ok(());
    };
    let method = request.method.as_str();
    let path = match request.path.as_str().strip_prefix("/x265") {
        Some("") => "/",
        Some(rest) => rest,
        None => request.path.as_str(),
    };
    let watch_dir = options.watch_dir.as_path();
    let status_file = options.status_file.as_path();
    let converter_log = options.converter_log.as_path();

    if method == "GET" && path == "/health" {
        let cfg = Config::load(&paths::share_path()).ok();
        let body = health::build_health_json(watch_dir, status_file, converter_log, cfg.as_ref());
        return http_util::write_response(
            &mut stream,
            "200 OK",
            "application/json; charset=utf-8",
            &body,
        );
    }
    if method == "GET" && (path == "/events" || path == "/api/events") {
        let topics = sse::parse_topics(&request.query);
        let _ = sse::stream(&mut stream, &topics, watch_dir, status_file, converter_log);
        return Ok(());
    }
    if let Some((code, body)) = control_api::handle(
        method,
        path,
        &request.query,
        &request.body,
        &hook_config.token,
    ) {
        return http_util::write_response(
            &mut stream,
            web_assets::status_text(code),
            "application/json; charset=utf-8",
            &body,
        );
    }
    if let Some((code, body)) = trash_api::handle(
        method,
        path,
        &request.query,
        &request.body,
        &hook_config.token,
    ) {
        return http_util::write_response(
            &mut stream,
            web_assets::status_text(code),
            "application/json; charset=utf-8",
            &body,
        );
    }

    if method == "POST" && path == "/retry" {
        let (code, body) =
            hooks::handle_retry(hook_config, &request.query, &request.body, watch_dir);
        return http_util::write_response(
            &mut stream,
            web_assets::status_text(code),
            "application/json; charset=utf-8",
            &body,
        );
    }

    if method == "POST" && (path == "/hooks/sonarr" || path == "/hooks/radarr") {
        let kind = if path.ends_with("sonarr") {
            "sonarr"
        } else {
            "radarr"
        };
        let (code, body) = hooks::handle_webhook(hook_config, kind, &request.query, &request.body);
        return http_util::write_response(
            &mut stream,
            web_assets::status_text(code),
            "application/json; charset=utf-8",
            &body,
        );
    }

    if method == "GET"
        && !path.starts_with("/api/")
        && !matches!(
            path,
            "/status" | "/history" | "/history.csv" | "/logs" | "/stats" | "/health" | "/settings"
        )
    {
        if let Some((content_type, data)) = web_dist::load(path) {
            return http_util::write_response_bytes(&mut stream, "200 OK", &content_type, &data);
        }
        if let Some((content_type, body)) = web_assets::asset(path) {
            return http_util::write_response(&mut stream, "200 OK", content_type, body);
        }
    }

    let (content_type, body) = if method == "GET" && (path == "/status" || path == "/api/status") {
        (
            "application/json; charset=utf-8",
            status_data::build_json(watch_dir, status_file, converter_log),
        )
    } else if method == "GET" && (path == "/history" || path == "/api/history") {
        let history_file = history::history_path_from_progress(status_file);
        (
            "application/json; charset=utf-8",
            history::load_json_items(&history_file, 200),
        )
    } else if method == "GET" && (path == "/history.csv" || path == "/api/history.csv") {
        let history_file = history::history_path_from_progress(status_file);
        return http_util::write_response(
            &mut stream,
            "200 OK",
            "text/csv; charset=utf-8",
            &history::load_csv(&history_file),
        );
    } else if method == "GET" && (path == "/logs" || path == "/api/logs") {
        (
            "application/json; charset=utf-8",
            status_data::logs_json(converter_log),
        )
    } else if method == "GET" && (path == "/stats" || path == "/api/stats") {
        (
            "application/json; charset=utf-8",
            stats::build_stats_json(status_file),
        )
    } else {
        let not_found = r#"{"error":"not found"}"#;
        return http_util::write_response(
            &mut stream,
            "404 Not Found",
            "application/json",
            not_found,
        );
    };

    http_util::write_response(&mut stream, "200 OK", content_type, &body)
}
