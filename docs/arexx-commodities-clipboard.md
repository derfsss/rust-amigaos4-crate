# rexx, commodities and clipboard: scripts, hot keys and copied text

## What they are for

Three small modules for a program that other programs and the user reach while it runs:

| Module | Library | What it does |
|---|---|---|
| `rexx` | rexxsyslib.library | An *ARexx host*: a named message port that ARexx scripts (and programs that speak ARexx) send commands to. |
| `commodities` | commodities.library | A *commodity*: an entry in the Exchange program's list, with system-wide hot keys. |
| `clipboard` | textclip.library | Reading and writing the text on the clipboard. |

Each opens its library itself the first time it is used (or uses the program's interface global when that is set).

Texts in all three are bytes in the system's character set, ISO 8859-1 unless the user changed it. `rexx::latin1_to_string` and `rexx::string_to_latin1` convert to and from a Rust `String`.

## Cargo features

```toml
[dependencies]
amigaos4 = { path = "...", features = ["rexxsys", "commodities", "textclip"] }
```

| Feature | Module | Pulls in |
|---|---|---|
| `rexxsys` | `rexx` | nothing |
| `commodities` | `commodities` | nothing |
| `textclip` | `clipboard` | nothing |

All three work in `std` programs and in no-C-runtime packages. `testprogs/libtest` tests them without a C runtime (`libtest rexx`, `cx`, `cxgui`, `clip`).

## rexx: an ARexx host

```rust
use amigaos4::rexx::{Host, RC_ERROR, RC_OK};
use amigaos4::signal::Cancel;

fn serve() -> amigaos4::Result<()> {
    let host = Host::open("MYPROG")?;
    loop {
        let got = Cancel::wait(host.signal_mask());
        if got & Cancel::MASK != 0 {
            return Ok(()); // Ctrl-C
        }
        while let Some(command) = host.next() {
            let text = command.text_lossy();
            match text.split_once(' ').unwrap_or((text.as_str(), "")) {
                ("VERSION", _) => command.reply_text("1.0"),
                ("QUIT", _) => {
                    command.reply(RC_OK, None);
                    return Ok(());
                }
                _ => command.fail(RC_ERROR, 0),
            }
        }
    }
}
```

A script talks to it like this:

```rexx
/* */
OPTIONS RESULTS
ADDRESS 'MYPROG'
'VERSION'
SAY 'version' result
'QUIT'
```

| Item | What it does |
|---|---|
| `Host::open(name)` | A public port. `name` is printable ASCII without spaces, upper case by convention. Closed on drop. |
| `host.signal_mask()` | The signal the port raises when a command arrives, for your wait. |
| `host.next()` | The next command, or `None`, from a script or from a program that sends its own `RexxMsg`. A message too short to be one is replied and skipped. |
| `command.bytes()`, `text_lossy()` | The command line as sent. |
| `command.wants_result()` | Did the script ask for a result string (`OPTIONS RESULTS`)? |
| `command.reply(rc, result)` | Answer: `rc` is the script's `RC`; with `rc` 0 and a script that wants one, `result` is its `RESULT`. |
| `command.reply_text(text)` | `reply(RC_OK, ...)` with a `&str`. |
| `command.fail(rc, secondary)` | Answer a failure. |
| `RC_OK`, `RC_WARN`, `RC_ERROR`, `RC_FATAL` | 0, 5, 10, 20. |

Rules:

- A `Command` holds the sender's message, and the sender waits until it is answered. Answer every command; one dropped unanswered replies `RC_FATAL`, and so does closing the host for what is still queued.
- The host does not refuse a name another port already has. A program that must run only once uses a unique commodity broker (below) or a unique application registration.
- ARexx itself (RexxMast) must be running for scripts to run; the host needs only the library.

Not wrapped: sending commands to another host, function hosts, starting scripts, reading a script's variables.

## commodities: a broker and hot keys

```rust
use amigaos4::commodities::{Broker, BrokerSpec, Event};
use amigaos4::signal::Cancel;

fn run() -> amigaos4::Result<()> {
    let broker = Broker::new(&BrokerSpec {
        name: "MyProg",
        title: "My program 1.0",
        description: "Hot key: ctrl alt m",
        ..Default::default()
    })?;
    broker.hot_key("ctrl alt m", 1)?;
    broker.activate(true);
    loop {
        let got = Cancel::wait(broker.signal_mask());
        if got & Cancel::MASK != 0 {
            return Ok(());
        }
        while let Some(event) = broker.next() {
            match event {
                Event::HotKey(1) => { /* do the thing */ }
                Event::Disable => broker.activate(false),
                Event::Enable => broker.activate(true),
                Event::Kill => return Ok(()),
                _ => {}
            }
        }
    }
}
```

| Item | What it does |
|---|---|
| `Broker::new(&spec)` | Registers the broker, inactive. `Err(Exists)` when one of that name runs already (unless `duplicates`); the first then gets `Event::Unique`. |
| `BrokerSpec` | `name` (23 characters kept), `title` and `description` (39 kept), `duplicates`, `show_hide` (the program has a window), `priority`. |
| `broker.hot_key(description, id)` | Adds a hot key. The description is what a user writes in a `CX_POPKEY` tool type: `"ctrl alt m"`, `"f10"`, `"lcommand shift help"`. `Err(InvalidArgument)` if it does not parse. |
| `broker.activate(on)` | Turns the broker and its hot keys on or off. |
| `broker.next()` | The next `Event`, copied and replied. |
| `commodities::command(name, Command)` | Sends Disable, Enable, Appear, Disappear or Kill to a broker by name, as Exchange does. `Ok(false)`: no such broker. |

Rules:

- The broker starts inactive: add the hot keys, then `activate(true)`.
- The program acts on Exchange's commands itself: `Disable` and `Enable` call `activate`, `Kill` ends the program, `Appear`/`Disappear` open and close its window, `Unique` (the user started it again) is usually treated as `Appear`.
- A hot key is swallowed: the key press does not reach the active window.
- By convention the user sets the hot key and priority in the icon's tool types (`CX_POPKEY`, `CX_PRIORITY`, `CX_POPUP`); read them with `workbench::tool_types`.

Not wrapped: custom and translate objects, signal objects, input expressions, the list of brokers.

## clipboard: text

```rust
use amigaos4::clipboard;

fn swap_case() -> amigaos4::Result<()> {
    if let Some(text) = clipboard::read_text()? {
        clipboard::write_text(&text.to_ascii_uppercase())?;
    }
    Ok(())
}
```

| Item | What it does |
|---|---|
| `clipboard::read_text()` | The text on the clipboard as bytes, or `None` when it holds no text. |
| `clipboard::write_text(bytes)` | Puts text on the clipboard (unit 0, as IFF FTXT). |

The text can hold ESC and CSI control sequences; the library does not filter them. The whole text is read or written in one call, so this is not for very large data.

## See also

- `locale-prefs-application.md`: `Application::notify` shows a pop-up message (Ringhio).
- `exec/tasks-and-sync.md`: `Cancel`, and Ctrl-C in `std` programs.
- `workbench.md`: tool types.
