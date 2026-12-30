use mo_fence_ipc::{Request, PROTOCOL_VERSION};
fn main() {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "help".into());
    let request = Request { version: PROTOCOL_VERSION, command: command.clone(), payload: serde_json::json!({"args": args.collect::<Vec<_>>()}) };
    println!("MO Fence CLI protocol v{}", request.version);
    match command.as_str() {
        "help" | "--help" | "-h" => println!("Commands planned: list, create-fence, add-item, workspace, arrange, peek"),
        _ => println!("Command '{}' is defined in the protocol scaffold; app IPC transport is not wired yet.", command),
    }
}
