# Errors and cleanup (4)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### 4. Errors and cleanup

Requirements · FR-10 · FR-13 · FR-24 · FR-59

#### 4.1 Failure categories

| Condition | Required behavior |
|---|---|
| Statically invalid operation | Reject at compile time and identify the failed requirement. |
| Recoverable failure | Return `Err(e)` in `result[T, E]`. |
| Optional absence | Return `None` in `T?`. |
| Failed mandatory runtime check | Trap before invalid access or publication. Use fallible APIs for recovery. |
| Task cancellation | Drain dependent work and run cleanup under 5.1 and 5.3. |
| Device failure | Report submission and completion failures separately under 6.5 and 7.4. |
| Violation of an unsafe precondition | Safe-language guarantees no longer apply. |

Host traps and `panic(message)` abort the process without exceptions or unwinding, even in a child task or a library loaded by a foreign process (9.1.1). Before it aborts, a Host trap writes one message to standard error in every build profile: the failed check with its values where they are known, then file, line and column. A task or kernel adds its name. The freestanding trap handler cannot return and receives a code for the failed check. `assert(condition)` evaluates its Boolean argument once in every profile and traps if false. Removing `debug_assert` must preserve program correctness. Never rely on it to establish a safety condition.

#### 4.2 Propagation and matching

```medusa
fn read_grade(text: str) -> result[Grade, GradeError]:
    value = parse[f64](text).map_err(GradeError.Parse)?
    return Grade.try_from(value).map_err(GradeError.Range)
```

Postfix `?` evaluates once, yields `x` from `Ok(x)` or `Some(x)`, or returns `Err(e)` or `None` through normal cleanup. The enclosing return requires the same error type or the corresponding optional form. Use `map_err` to convert errors and `ok_or` to convert absence into failure.

Reject unused `result` values. `_ = expression` explicitly discards a result but cannot abandon an outstanding event (7.2). Combine distinct failure types in a tagged error enum.

#### 4.3 Failure boundaries

Apply 3.12 on every non-aborting exit. A `defer` action cannot suspend, return or propagate failure. Operations requiring a successful commit expose an explicit fallible `finish()` or `close()`. Destructors release resources without committing pending writes.

`async with` waits for asynchronous cleanup even during cancellation. A fallible cleanup requires an enclosing result with a compatible error type. If the body succeeds, a cleanup error replaces success. If the body already failed or was cancelled, preserve that outcome and report cleanup errors as secondary diagnostics.

#### 4.4 Cleanup after a failure

`errdefer expression` registers an action as `defer` does, in one common order with it. It runs only when the function ends with `Err`, by `?` or by `return`, or when its task is cancelled. It does not run after `Ok`, after `None`, or when a loop or block ends without leaving the function. An action registered in a block that has ended is gone.

```text
fn save(path: str, data: bytes) -> result[unit, IoError]:
    temporary = path + ".new"
    fs.write_bytes(temporary, data)?
    errdefer remove_quietly(temporary)
    check_file(temporary)?
    return publish(temporary, path)
```

- Accept it only in a function that returns `result`, and in an `async` function.
- The rules of 4.3 for `defer` hold: no suspension, no return, no propagation. The action cannot change the error that is being returned.
- Check names, moves and loans of the action at each exit where it can run.
- An action that consumes a place with `move` is skipped on a path where that place was moved before. So `errdefer (move transaction).abort()` may stand before `return (move transaction).commit()`: a failed `commit` has taken the transaction, and its contract says what became of it.
- An aborting trap runs no action (3.12).
