// Running an IO description: the impl Interp block that executes a Desc
// against an Executor (execute, execute_chain, schedule, step). eval.rs reads this file with include!, so the
// items stay in the eval module and the compiler builds to the same
// instructions it did when they sat in eval.rs (kanso#1867). cargo fmt does
// not reach an included file, so CI's format job checks the files under
// src/'s subdirectories itself.

impl<'a> Interp<'a> {
    /// The status the program ended itself with, if it did. Asking forgets
    /// it, so one test's exit is not read as the next one's.
    pub fn exited(&self) -> Option<u8> {
        self.exited.take()
    }

    pub fn execute(&self, desc: &Desc, executor: &mut dyn Executor) -> EvalResult {
        match desc {
            Desc::Print(text, _) => {
                executor.print(text);
                Ok(Value::Done)
            }
            Desc::Bind(..) => self.execute_chain(Rc::new(desc.clone()), executor),
            Desc::Join(..) | Desc::Contain(_) | Desc::Concur(..) | Desc::ConcurResume(..) => {
                self.schedule(desc, executor)
            }
            Desc::Defer(callee) => match self.call_value(callee.clone(), vec![], Span::at(0, 0))? {
                Value::Desc(next) => self.execute(&next, executor),
                other => Ok(other),
            },
            Desc::Sleep(ms) => {
                executor.sleep(*ms);
                Ok(Value::Done)
            }
            Desc::Random(n) => Ok(Value::int(executor.random(*n))),
            Desc::Nil => Ok(Value::Done),
            Desc::Settled(v) => Ok(v.clone()),
            Desc::Args => {
                let list = executor
                    .args()
                    .into_iter()
                    .map(|arg: String| Value::Str(Text::from(arg)))
                    .collect();
                Ok(Value::List(Rc::new(list)))
            }
            Desc::Stdin => Ok(match executor.stdin() {
                Ok(text) => Value::Str(Text::from(text)),
                Err(reason) => refused(reason),
            }),
            // the line without its ending, or `done` when the input has ended
            Desc::ReadLine => Ok(match executor.read_line() {
                Ok(Some(line)) => Value::Str(Text::from(line)),
                Ok(None) => Value::Done,
                Err(reason) => refused(reason),
            }),
            // The text, or `none` for a file that is not there — the std
            // wrapper names the second `file_not_found`, because a builtin
            // cannot name a type declared in kanso.
            Desc::ReadFile(path) => Ok(match executor.read_file(path) {
                Ok(found) => read_value(found),
                Err(reason) => refused(reason),
            }),
            Desc::ReadBytes(path) => Ok(match executor.read_bytes(path) {
                Ok(Some(raw)) => Value::Bytes(Rc::new(raw)),
                Ok(None) => Value::NoneV,
                Err(reason) => refused(reason),
            }),
            Desc::RandomBytes(n) => match executor.random_bytes(*n) {
                Ok(raw) => Ok(Value::Bytes(Rc::new(raw))),
                Err(message) => Err(RuntimeError { at: None, message, span: Span::at(0, 0) }),
            },
            // three answers in a list, which the std wrapper turns into a
            // record: a builtin cannot name a type declared in kanso.
            Desc::Run(cmd, argv) => Ok(match executor.run(cmd, argv) {
                Ok(done) => ran_value(done),
                Err(reason) => refused(reason),
            }),
            // Only reached outside a parallel group; step() starts and awaits.
            Desc::Await(handle) => Ok(match executor.finished(*handle) {
                Ok(Some(done)) => ran_value(done),
                Ok(None) => refused("it is still running".to_string()),
                Err(reason) => refused(reason),
            }),
            Desc::Write(text) => {
                executor.write(text);
                Ok(Value::Done)
            }
            Desc::WriteErr(text) => {
                executor.write_err(text);
                Ok(Value::Done)
            }
            Desc::Exit(status) => {
                self.exited.set(Some(*status));
                Err(RuntimeError {
                    at: None,
                    message: format!("the program ended itself with status {status}"),
                    span: Span::at(0, 0),
                })
            }
            Desc::Env(name) => Ok(match executor.env(name) {
                Some(value) => Value::Str(Text::from(value)),
                None => Value::NoneV,
            }),
            Desc::Now => Ok(Value::int(executor.now())),
            Desc::Exists(path) => Ok(match executor.exists(path) {
                true => Value::True,
                false => Value::False,
            }),
            Desc::IsDir(path) => Ok(match executor.is_dir(path) {
                true => Value::True,
                false => Value::False,
            }),
            // milliseconds since the epoch, or `none` for a file that is not
            // there, which os/modified names `file_not_found`
            Desc::Modified(path) => Ok(match executor.modified(path) {
                Ok(Some(ms)) => Value::int(ms),
                Ok(None) => Value::NoneV,
                Err(reason) => refused(reason),
            }),
            Desc::ListDir(path) => Ok(match executor.list_dir(path) {
                Ok(Some(names)) => Value::List(Rc::new(
                    names.into_iter().map(|arg: String| Value::Str(Text::from(arg))).collect(),
                )),
                Ok(None) => Value::NoneV,
                Err(reason) => refused(reason),
            }),
            Desc::MakeDir(path) => Ok(match executor.make_dir(path) {
                Ok(()) => Value::Done,
                Err(reason) => refused(reason),
            }),
            Desc::WriteFile(path, content) => Ok(match executor.write_file(path, content) {
                Ok(()) => Value::Done,
                Err(reason) => refused(reason),
            }),
            Desc::WriteBytes(path, raw) => Ok(match executor.write_bytes(path, raw) {
                Ok(()) => Value::Done,
                Err(reason) => refused(reason),
            }),
            Desc::Start(cmd, argv) => Ok(match executor.start(cmd, argv) {
                Ok(handle) => Value::int(handle),
                Err(reason) => refused(reason),
            }),
            Desc::Kill(handle) => Ok(match executor.kill(*handle) {
                Ok(()) => Value::Done,
                Err(reason) => refused(reason),
            }),
            // Outside a group no other fiber can take or give, so a pool that
            // cannot answer now never will.
            Desc::PoolMake(n) => Ok(self.pool_make(*n)),
            Desc::PoolTake(handle) => self.pool_take(*handle).ok_or_else(|| stuck(desc)),
            Desc::PoolGive(handle, v) => match self.pool_give(*handle, v) {
                true => Ok(Value::Done),
                false => Err(stuck(desc)),
            },
            Desc::Listen(port) => Ok(match executor.listen(*port) {
                Ok(handle) => Value::int(handle),
                Err(reason) => refused(reason),
            }),
            Desc::SocketPort(listener) => Ok(match executor.socket_port(*listener) {
                Ok(port) => Value::int(port),
                Err(reason) => refused(reason),
            }),
            Desc::Peer(conn) => Ok(match executor.peer(*conn) {
                Ok(address) => Value::Str(Text::from(address)),
                Err(reason) => refused(reason),
            }),
            // Reached only outside a parallel group; step() yields instead of
            // arriving here. No other fiber can connect then, but a client
            // outside the program can, so this waits for one.
            Desc::Accept(listener) => Ok(match executor.accept_waiting(*listener) {
                Ok(handle) => Value::int(handle),
                Err(reason) => refused(reason),
            }),
            Desc::Receive(conn) => Ok(match executor.receive(*conn) {
                Ok(text) => Value::Str(Text::from(text)),
                Err(reason) => refused(reason),
            }),
            Desc::ReceiveBytes(conn) => Ok(match executor.receive_bytes(*conn) {
                Ok(raw) => Value::Bytes(Rc::new(raw)),
                Err(reason) => refused(reason),
            }),
            Desc::Dial(host, port) => Ok(match executor.dial(host, *port) {
                Ok(handle) => Value::int(handle),
                Err(reason) => refused(reason),
            }),
            Desc::Secure(conn, host) => Ok(match executor.secure(*conn, host) {
                Ok(handle) => Value::int(handle),
                Err(reason) => refused(reason),
            }),
            Desc::Send(conn, text) => Ok(match executor.send(*conn, text) {
                Ok(()) => Value::Done,
                Err(reason) => refused(reason),
            }),
            Desc::SendBytes(conn, raw) => Ok(match executor.send_bytes(*conn, raw) {
                Ok(()) => Value::Done,
                Err(reason) => refused(reason),
            }),
            // Outside the scheduler there is no other fiber to run, so a send
            // it began is finished where it stands.
            Desc::Sending(whole, sent) => {
                let (conn, raw) = sent_bytes(whole);
                Ok(match executor.send_bytes(conn, &raw[(*sent).min(raw.len())..]) {
                    Ok(()) => Value::Done,
                    Err(reason) => refused(reason),
                })
            }
            Desc::CloseSocket(handle) => Ok(match executor.close_socket(*handle) {
                Ok(()) => Value::Done,
                Err(reason) => refused(reason),
            }),
        }
    }

    /// Sequencing runs as a loop. Each link answers the description to run
    /// next, which becomes the next iteration rather than a nested call, so a
    /// program that sequences a million effects holds one frame. Only the
    /// continuation is flattened: a link's own left side is a step to run
    /// before the chain advances, and nests as deep as it is written.
    fn execute_chain(&self, start: Rc<Desc>, executor: &mut dyn Executor) -> EvalResult {
        let origin = Span::at(0, 0);
        let mut current = start;
        loop {
            let next = match &*current {
                Desc::Bind(inner, callee) => {
                    let yielded = self.execute(inner, executor)?;
                    match self.bound(yielded, callee, origin)? {
                        Value::Desc(d) => d,
                        other => return Ok(other),
                    }
                }
                leaf => return self.execute(leaf, executor),
            };
            current = next;
        }
    }

    /// Run a parallel group as cooperative green threads. Each member is a
    /// fiber; a fiber runs until it finishes or blocks on `sleep`, at which
    /// point the scheduler advances to the next fiber. The policy is fully
    /// deterministic — always resume the fiber with the earliest wake time,
    /// ties broken by spawn order — so a concurrent program's output is
    /// byte-identical across engines and runs, which the goldens require.
    /// Members' *values* are discarded: a group yields none. Contained work
    /// with no group around it is a group of one, and yields what it answered.
    fn schedule(&self, join: &Desc, executor: &mut dyn Executor) -> EvalResult {
        let mut fibers: Vec<Fiber> = match join {
            Desc::Join(a, b) => vec![
                Fiber { wake: 0, work: a.clone(), group: 0, slot: Some(0) },
                Fiber { wake: 0, work: b.clone(), group: 0, slot: Some(1) },
            ],
            Desc::Concur(members, _) => members
                .iter()
                .enumerate()
                .map(|(k, work)| Fiber { wake: 0, work: work.clone(), group: 0, slot: Some(k) })
                .collect(),
            other => vec![Fiber { wake: 0, work: Rc::new(other.clone()), group: 0, slot: None }],
        };
        let (root_vals, root_cont) = match join {
            Desc::Concur(members, k) => (Some(vec![Value::NoneV; members.len()]), Some(k.clone())),
            _ => (None, None),
        };
        let mut groups = vec![Group {
            remaining: fibers.len(),
            parent: None,
            parent_slot: None,
            rejoin: None,
            vals: root_vals,
            cont: root_cont,
            tail_val: None,
        }];
        let mut free: Vec<usize> = Vec::new();
        let mut now = 0u64;
        let mut answered = Value::NoneV;
        // wall-credit: real time spent computing counts against a pending
        // wait, so compute overlaps sleeps in wall-clock. the transcript
        // stays purely logical — only the physical wait shrinks.
        #[cfg(not(target_arch = "wasm32"))]
        let wall_start = std::time::Instant::now();
        while !fibers.is_empty() {
            // A take or give went through: the fibers parked on a pool try
            // again, in spawn order, and nothing is stuck any more.
            if self.pool_moved.replace(false) {
                for fiber in fibers.iter_mut().filter(|f| f.wake == PARKED) {
                    fiber.wake = now;
                }
            }
            let mut pick = 0;
            for (at, fiber) in fibers.iter().enumerate() {
                if fiber.wake < fibers[pick].wake {
                    pick = at;
                }
            }
            // Every fiber is parked on a pool: nothing can give or take, so
            // the program is stuck, and it ends saying what the first of them
            // waits for.
            if fibers[pick].wake == PARKED {
                return Err(stuck(&fibers[pick].work));
            }
            let wake = fibers[pick].wake;
            if wake > now {
                // Every fiber is waiting. Where some wait on sockets the
                // wait is on those, for as long as the earliest fiber on the
                // clock allows: asking each socket again every millisecond
                // answered a read up to a millisecond late and woke an idle
                // server a thousand times a second (#2405). A socket that is
                // ready makes its fiber due now, and one that is not stays a
                // tick away. The clock moves to the time that passed, and no
                // further than the fiber it was waiting for.
                #[cfg(not(target_arch = "wasm32"))]
                if self.sock_waiting.get()
                    && self.awaited(&mut fibers, &mut now, wall_start, executor)
                {
                    continue;
                }
                #[cfg(not(target_arch = "wasm32"))]
                if executor.virtual_time() {
                    executor.sleep(wake - now);
                } else {
                    let elapsed = wall_start.elapsed().as_millis() as u64;
                    if wake > elapsed {
                        executor.sleep(wake - elapsed);
                    }
                }
                #[cfg(target_arch = "wasm32")]
                executor.sleep(wake - now);
                now = wake;
            }
            let work = fibers[pick].work.clone();
            let step = match self.step(&work, executor) {
                Ok(step) => step,
                Err(died) => {
                    contained(&mut fibers, &mut groups, &mut free, pick, now, self.why(died)?)?;
                    self.crashes_contained.set(self.crashes_contained.get() + 1);
                    continue;
                }
            };
            match step {
                Step::Blocked(ms, cont) => {
                    fibers[pick].wake = if ms == PARKED { PARKED } else { now + ms };
                    fibers[pick].work = cont;
                }
                Step::Forked(spawned, rejoin, cont) => {
                    let collects = cont.is_some();
                    let vals = collects.then(|| vec![Value::NoneV; spawned.len()]);
                    let made = Group {
                        remaining: spawned.len(),
                        parent: Some(fibers[pick].group),
                        parent_slot: fibers[pick].slot,
                        rejoin,
                        vals,
                        cont,
                        tail_val: None,
                    };
                    let group = match free.pop() {
                        Some(slot) => {
                            groups[slot] = made;
                            slot
                        }
                        None => {
                            groups.push(made);
                            groups.len() - 1
                        }
                    };
                    let at = pick;
                    fibers.remove(at);
                    for (k, work) in spawned.into_iter().enumerate() {
                        fibers.insert(at + k, Fiber { wake: now, work, group, slot: Some(k) });
                    }
                }
                Step::Done(v) => {
                    let group = fibers[pick].group;
                    let slot = fibers[pick].slot;
                    fibers.remove(pick);
                    if let (Some(slot), Some(vals)) = (slot, groups[group].vals.as_mut()) {
                        vals[slot] = v.clone();
                    } else if groups[group].vals.is_none() && slot == Some(1) {
                        groups[group].tail_val = Some(v.clone());
                    }
                    groups[group].remaining -= 1;
                    let Some(parent) = groups[group].parent else {
                        if groups[group].remaining == 0 && groups[group].vals.is_some() {
                            let cont = groups[group].cont.take();
                            let mut vals = groups[group].vals.take().unwrap();
                            match cont {
                                Some(Value::NoneV | Value::Done) => {
                                    answered = vals.pop().unwrap_or(Value::NoneV);
                                }
                                Some(k) => {
                                    groups[group].remaining = 1;
                                    fibers.insert(
                                        0,
                                        Fiber {
                                            wake: now,
                                            work: Rc::new(Desc::ConcurResume(vals, k)),
                                            group: 0,
                                            slot: None,
                                        },
                                    );
                                }
                                None => answered = Value::NoneV,
                            }
                            continue;
                        }
                        if groups[group].vals.is_none() && slot != Some(0) {
                            answered = v;
                        }
                        continue;
                    };
                    // The member that finishes a group hands its place to the
                    // work after the join, in the group the fiber that
                    // reached the join belonged to; that fiber still counts
                    // there, so the parent's count is left alone.
                    if groups[group].remaining == 0 {
                        let pslot = groups[group].parent_slot;
                        let settled = match (groups[group].cont.take(), groups[group].vals.take()) {
                            (Some(Value::NoneV | Value::Done), Some(mut vals)) => {
                                Rc::new(Desc::Settled(vals.pop().unwrap_or(Value::NoneV)))
                            }
                            (Some(cont), Some(vals)) => Rc::new(Desc::ConcurResume(vals, cont)),
                            _ => Rc::new(Desc::Settled(
                                groups[group].tail_val.take().unwrap_or(Value::NoneV),
                            )),
                        };
                        let work = match groups[group].rejoin.take() {
                            Some(rejoin) => rejoin(settled),
                            None => settled,
                        };
                        fibers.insert(pick, Fiber { wake: now, work, group: parent, slot: pslot });
                        groups[group].parent = None;
                        groups[group].parent_slot = None;
                        groups[group].tail_val = None;
                        free.push(group);
                    } else if groups[group].remaining == 1 && groups[group].rejoin.is_none() {
                        let pass_join = groups[group].cont.is_none() && slot == Some(0);
                        let pass_tail =
                            matches!(groups[group].cont, Some(Value::NoneV | Value::Done))
                                && groups[group].vals.as_ref().is_some_and(|v| !v.is_empty());
                        let last_slot = groups[group].vals.as_ref().map(|v| v.len() - 1);
                        let pslot = groups[group].parent_slot;
                        let promoted = if pass_join {
                            match fibers.iter_mut().find(|f| f.group == group) {
                                Some(last) => {
                                    last.group = parent;
                                    last.slot = pslot;
                                    true
                                }
                                None => {
                                    let nested = groups
                                        .iter_mut()
                                        .find(|g| g.remaining > 0 && g.parent == Some(group))
                                        .expect("a group's last member is a fiber or a group");
                                    nested.parent = Some(parent);
                                    nested.parent_slot = pslot;
                                    true
                                }
                            }
                        } else if pass_tail {
                            if let Some(last) =
                                fibers.iter_mut().find(|f| f.group == group && f.slot == last_slot)
                            {
                                last.group = parent;
                                last.slot = pslot;
                                true
                            } else if let Some(nested) = groups.iter_mut().find(|g| {
                                g.remaining > 0
                                    && g.parent == Some(group)
                                    && g.parent_slot == last_slot
                            }) {
                                nested.parent = Some(parent);
                                nested.parent_slot = pslot;
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        if promoted {
                            groups[group].parent = None;
                            groups[group].parent_slot = None;
                            groups[group].remaining = 0;
                            groups[group].vals = None;
                            groups[group].cont = None;
                            groups[group].tail_val = None;
                            free.push(group);
                        }
                    }
                }
            }
        }
        Ok(answered)
    }

    /// What a crash says, for the work that contains it: the message, and
    /// under it the place. A program that ended itself or ran out of stack
    /// has not crashed in this sense, and nothing contains it.
    #[cold]
    fn why(&self, died: RuntimeError) -> Result<Crash, RuntimeError> {
        if self.exited.get().is_some() || died.message == OUT_OF_STACK {
            return Err(died);
        }
        Ok(Crash(died))
    }

    /// One step of contained work. What it answers is finished before it is
    /// handed over: a binding nobody has read yet may still crash, and it is
    /// the work's to crash with.
    #[cold]
    #[inline(never)]
    fn step_contained(
        &self,
        work: &Rc<Desc>,
        executor: &mut dyn Executor,
    ) -> Result<Step, RuntimeError> {
        let wrap = |left| Rc::new(Desc::Contain(left));
        let stepped = self.step(work, executor).and_then(|step| {
            Ok(match step {
                Step::Blocked(ms, left) => Step::Blocked(ms, wrap(left)),
                Step::Forked(members, rejoin, cont) => {
                    Step::Forked(members, around(rejoin, wrap), cont)
                }
                Step::Done(v) => Step::Done(self.finished(v)?),
            })
        });
        match stepped {
            Ok(step) => Ok(step),
            Err(died) => {
                let crash = self.why(died)?;
                self.crashes_contained.set(self.crashes_contained.get() + 1);
                Ok(Step::Done(crash.answer()))
            }
        }
    }

    /// The value with every binding in it computed, first to last. What a
    /// function holds is left alone, since nothing here calls it. The values
    /// still to look at are kept in a list, so a long chain of records costs
    /// no stack.
    fn finished(&self, value: Value) -> EvalResult {
        let value = self.force_thunk(value)?;
        let mut seen: crate::hash::Set<*const ()> = crate::hash::Set::default();
        let mut left = vec![value.clone()];
        while let Some(next) = left.pop() {
            let next = self.force_thunk(next)?;
            let from = left.len();
            match &next {
                Value::Record { fields, .. } if seen.insert(Rc::as_ptr(fields).cast()) => {
                    left.extend(fields.borrow().iter().cloned());
                }
                Value::List(items) if seen.insert(Rc::as_ptr(items).cast()) => {
                    left.extend(items.iter().cloned());
                }
                Value::Map(entries) if seen.insert(Rc::as_ptr(entries).cast()) => {
                    left.extend(entries.iter().map(|(_, v)| v.clone()));
                }
                Value::Sub { inner, .. } => left.push((**inner).clone()),
                _ => {}
            }
            left[from..].reverse();
        }
        Ok(value)
    }

    /// The scheduler's wait when a fiber is waiting on a socket: `true` when
    /// it waited, and the pick is to be made again. What each fiber waits on
    /// is read from the work it has left, so nothing is kept per fiber and
    /// nothing is done per step. Answers `false`, having waited for nothing,
    /// when no fiber waits on a socket or the executor cannot wait on one.
    ///
    /// Kept out of line and cold: the interpreted corpus opens no socket,
    /// and it ran longer with this folded into the scheduler's loop.
    #[cfg(not(target_arch = "wasm32"))]
    #[cold]
    #[inline(never)]
    fn awaited(
        &self,
        fibers: &mut [Fiber],
        now: &mut u64,
        wall_start: std::time::Instant,
        executor: &mut dyn Executor,
    ) -> bool {
        let waits: Vec<Option<(i64, bool)>> =
            fibers.iter().map(|f| waited_socket(&f.work)).collect();
        let on: Vec<(i64, bool)> = waits.iter().flatten().copied().collect();
        self.sock_waiting.set(!on.is_empty());
        if on.is_empty() {
            return false;
        }
        let clocked = fibers.iter().zip(&waits).filter(|(f, w)| w.is_none() && f.wake != PARKED);
        let due = clocked.map(|(f, _)| f.wake).min();
        // Until a socket is ready or the fiber on the clock is due. A wait
        // that comes back a moment early is neither, and waits again, so one
        // wait is one thing waited for.
        let ready = loop {
            let elapsed = wall_start.elapsed().as_millis() as u64;
            let Some(ready) = executor.await_sockets(&on, due.map(|d| d.saturating_sub(elapsed)))
            else {
                return false;
            };
            let passed = wall_start.elapsed().as_millis() as u64;
            if ready.iter().any(|r| *r) || due.is_some_and(|d| passed >= d) {
                break ready;
            }
        };
        self.sock_waits.set(self.sock_waits.get() + 1);
        *now = (*now).max(wall_start.elapsed().as_millis() as u64);
        if let Some(due) = due {
            *now = (*now).min(due);
        }
        let waiting = fibers.iter_mut().zip(&waits).filter(|(_, w)| w.is_some());
        for ((fiber, _), ready) in waiting.zip(ready) {
            fiber.wake = if ready { *now } else { *now + 1 };
        }
        true
    }

    /// Advance one fiber until it finishes (`Done`) or hits a `sleep`
    /// (`Blocked`, carrying the rest of its work). Blocking threads back up
    /// through `Bind`, so the continuation is always the remaining
    /// description — no saved stack, no coroutine.
    ///
    /// A chain whose links never block runs within one step. Each link that
    /// answers another description goes round this loop rather than into a
    /// deeper call: the recursion it replaced held a frame per link and
    /// overflowed the stack at three million of them (#2276).
    fn step(&self, desc: &Rc<Desc>, executor: &mut dyn Executor) -> Result<Step, RuntimeError> {
        let origin = Span::at(0, 0);
        let mut desc = desc.clone();
        loop {
            match &*desc {
                Desc::Bind(inner, callee) => match self.step(inner, executor)? {
                    Step::Blocked(ms, cont) => return Ok(Step::Blocked(ms, relinked(&desc, cont))),
                    Step::Forked(members, rejoin, cont) => {
                        let link = desc.clone();
                        return Ok(Step::Forked(
                            members,
                            around(rejoin, move |done| relinked(&link, done)),
                            cont,
                        ));
                    }
                    Step::Done(yielded) => match self.bound(yielded, callee, origin)? {
                        Value::Desc(next) => desc = next,
                        other => return Ok(Step::Done(other)),
                    },
                },
                Desc::ConcurResume(vals, callee) => {
                    match self.call_chunked(callee, vals, origin)? {
                        Value::Desc(next) => desc = next,
                        other => return Ok(Step::Done(other)),
                    }
                }
                Desc::Defer(callee) => match self.call_value(callee.clone(), vec![], origin)? {
                    Value::Desc(next) => desc = next,
                    other => return Ok(Step::Done(other)),
                },
                _ => return self.step_leaf(&desc, executor),
            }
        }
    }

    /// One step of anything but a chain word.
    /// A send, from the byte it has reached. What the connection takes now
    /// is counted, and when it will take no more the fiber is left holding
    /// the send and that count, so it picks up where it stopped and no byte
    /// is copied to remember the rest. The connection is asked at least
    /// once, so a send of nothing still learns that its handle names none.
    ///
    /// Kept out of line and cold, as `awaited` is: the interpreted corpus
    /// opens no socket.
    #[cold]
    #[inline(never)]
    fn send_on(
        &self,
        whole: &Rc<Desc>,
        mut sent: usize,
        executor: &mut dyn Executor,
    ) -> Result<Step, RuntimeError> {
        let (conn, raw) = sent_bytes(whole);
        loop {
            match executor.send_some(conn, &raw[sent.min(raw.len())..]) {
                Ok(Some(taken)) => sent += taken,
                Ok(None) => {
                    self.sock_waiting.set(true);
                    return Ok(Step::Blocked(1, Rc::new(Desc::Sending(whole.clone(), sent))));
                }
                Err(reason) => return Ok(Step::Done(refused(reason))),
            }
            if sent >= raw.len() {
                return Ok(Step::Done(Value::Done));
            }
        }
    }

    fn step_leaf(
        &self,
        desc: &Rc<Desc>,
        executor: &mut dyn Executor,
    ) -> Result<Step, RuntimeError> {
        match &**desc {
            Desc::Sleep(ms) => Ok(Step::Blocked(*ms, Rc::new(Desc::Nil))),
            // A join the fiber reaches is the scheduler's to run, beside the
            // fibers already running, rather than a second scheduler inside
            // this step that the others wait on (#2263).
            Desc::Join(a, b) => Ok(Step::Forked(vec![a.clone(), b.clone()], None, None)),
            Desc::Concur(members, k) => Ok(Step::Forked(members.clone(), None, Some(k.clone()))),
            Desc::Contain(work) => self.step_contained(work, executor),
            // A fiber waiting for a connection is a fiber with nothing to do:
            // it goes back in the queue and the group's other statements run,
            // which is how anything ever connects to it.
            // A take from an empty pool, or a give to a full one, parks the
            // fiber until another fiber gives or takes (#2264).
            Desc::PoolTake(handle) => match self.pool_take(*handle) {
                Some(v) => Ok(Step::Done(v)),
                None => Ok(Step::Blocked(PARKED, desc.clone())),
            },
            Desc::PoolGive(handle, v) => match self.pool_give(*handle, v) {
                true => Ok(Step::Done(Value::Done)),
                false => Ok(Step::Blocked(PARKED, desc.clone())),
            },
            Desc::Accept(listener) => match executor.accept(*listener) {
                Ok(Some(handle)) => Ok(Step::Done(Value::int(handle))),
                Ok(None) => {
                    self.sock_waiting.set(true);
                    Ok(Step::Blocked(1, desc.clone()))
                }
                Err(reason) => Ok(Step::Done(refused(reason))),
            },
            // A read with nothing arrived yet waits the same way, so a program
            // can be both ends of a connection: the fiber reading yields, and
            // the one that will write runs.
            Desc::Receive(conn) | Desc::ReceiveBytes(conn) => match executor.readable(*conn) {
                Ok(false) => {
                    self.sock_waiting.set(true);
                    Ok(Step::Blocked(1, desc.clone()))
                }
                Ok(true) => Ok(Step::Done(self.execute(desc, executor)?)),
                Err(reason) => Ok(Step::Done(refused(reason))),
            },
            // A send the connection has no room for waits the same way, so
            // one client that has stopped reading holds its own fiber and no
            // other (#2407).
            Desc::Send(..) | Desc::SendBytes(..) => self.send_on(desc, 0, executor),
            Desc::Sending(whole, sent) => self.send_on(whole, *sent, executor),
            // Same shape for a process: start it, then wait by yielding, so
            // the other statements of the group run while it does.
            Desc::Run(cmd, argv) => match executor.start(cmd, argv) {
                Ok(handle) => Ok(Step::Blocked(1, Rc::new(Desc::Await(handle)))),
                Err(reason) => Ok(Step::Done(refused(reason))),
            },
            Desc::Await(handle) => match executor.finished(*handle) {
                Ok(Some(done)) => Ok(Step::Done(ran_value(done))),
                Ok(None) => Ok(Step::Blocked(1, desc.clone())),
                Err(reason) => Ok(Step::Done(refused(reason))),
            },
            // leaf effects run to completion synchronously
            _ => Ok(Step::Done(self.execute(desc, executor)?)),
        }
    }
}

/// A fiber the scheduler holds: when it may run next, what it has left, and
/// the group it counts toward.
struct Fiber {
    wake: u64,
    work: Rc<Desc>,
    group: usize,
    slot: Option<usize>,
}

/// A parallel group: how many members are still running, the group the fiber that reached its join counted
/// toward, and the work after that join, if the join was not all the fiber
/// had left. The group a scheduler starts with has no parent. A slot whose group has finished has no parent
/// and no members, and the next join takes it.
struct Group {
    remaining: usize,
    parent: Option<usize>,
    parent_slot: Option<usize>,
    rejoin: Option<Rejoin>,
    vals: Option<Vec<Value>>,
    cont: Option<Value>,
    tail_val: Option<Value>,
}

/// A crash that some work around it may contain.
struct Crash(RuntimeError);

impl Crash {
    /// What the contained work answers in its place, which `std/fiber` names
    /// `crashed`.
    fn answer(&self) -> Value {
        let said = format!("{}\n{}", self.0.message, self.0.place());
        refused(said.trim_end().to_string())
    }
}

/// A fiber crashed with nothing in its own work to contain it. The join it
/// was started by may stand inside contained work, or the one that started
/// that: the nearest such ends every fiber started under it, and its place
/// goes to what follows the work. With none the crash is the program's.
#[cold]
#[inline(never)]
fn contained(
    fibers: &mut Vec<Fiber>,
    groups: &mut [Group],
    free: &mut Vec<usize>,
    pick: usize,
    now: u64,
    crash: Crash,
) -> Result<(), RuntimeError> {
    let mut at = fibers[pick].group;
    let (parent, parent_slot, work) = loop {
        let Some(parent) = groups[at].parent else { return Err(crash.0) };
        let after = groups[at].rejoin.as_ref().map(|r| r(Rc::new(Desc::Nil)));
        match after.and_then(|after| cut(&after, &crash)) {
            Some(work) => break (parent, groups[at].parent_slot, work),
            None => at = parent,
        }
    };
    let under = |mut group: usize, groups: &[Group]| loop {
        if group == at {
            return true;
        }
        match groups[group].parent {
            Some(up) => group = up,
            None => return false,
        }
    };
    let ended: Vec<bool> = fibers.iter().map(|f| under(f.group, groups)).collect();
    let place = ended.iter().position(|e| *e).expect("the fiber that crashed is under it");
    let mut each = ended.iter();
    fibers.retain(|_| !each.next().expect("one answer a fiber"));
    let gone: Vec<usize> =
        (0..groups.len()).filter(|g| groups[*g].parent.is_some() && under(*g, groups)).collect();
    for group in gone {
        groups[group] = Group {
            remaining: 0,
            parent: None,
            parent_slot: None,
            rejoin: None,
            vals: None,
            cont: None,
            tail_val: None,
        };
        free.push(group);
    }
    fibers.insert(place, Fiber { wake: now, work, group: parent, slot: parent_slot });
    Ok(())
}

/// The work after a join with its innermost contained part ended by `crash`,
/// or `None` when no part of it is contained.
fn cut(work: &Rc<Desc>, crash: &Crash) -> Option<Rc<Desc>> {
    match &**work {
        Desc::Bind(inner, _) => cut(inner, crash).map(|inner| relinked(work, inner)),
        Desc::Contain(inner) => Some(match cut(inner, crash) {
            Some(inner) => Rc::new(Desc::Contain(inner)),
            None => Rc::new(Desc::Settled(crash.answer())),
        }),
        _ => None,
    }
}

/// The step a fiber stands at, under the chain words and the contained work
/// around it.
fn innermost(work: &Desc) -> &Desc {
    let mut at = work;
    while let Desc::Bind(inner, _) | Desc::Contain(inner) = at {
        at = inner;
    }
    at
}

/// The socket a fiber is waiting on, by its handle, and whether it waits to
/// write: a listener nobody has called, a connection nothing has arrived on,
/// or one with no room for the rest of a send, found under the chain words
/// around it. A fiber the scheduler holds with one of these at the bottom of
/// its work asked it and was told not yet.
#[cfg(not(target_arch = "wasm32"))]
fn waited_socket(work: &Rc<Desc>) -> Option<(i64, bool)> {
    match innermost(work) {
        Desc::Accept(handle) | Desc::Receive(handle) | Desc::ReceiveBytes(handle) => {
            Some((*handle, false))
        }
        Desc::Sending(whole, _) => Some((sent_bytes(whole).0, true)),
        _ => None,
    }
}

/// The connection and the bytes of a send, whichever value carries them.
fn sent_bytes(send: &Desc) -> (i64, &[u8]) {
    match send {
        Desc::Send(conn, text) => (*conn, text.as_bytes()),
        Desc::SendBytes(conn, raw) => (*conn, raw),
        _ => (-1, &[]),
    }
}

/// The same chain link with a different subject: the rest of the work once
/// the subject blocked or forked part way through.
fn relinked(link: &Desc, subject: Rc<Desc>) -> Rc<Desc> {
    Rc::new(match link {
        Desc::Bind(_, callee) => Desc::Bind(subject, callee.clone()),
        _ => unreachable!("only a chain is relinked"),
    })
}

/// A rejoin with one more layer around it. No rejoin is a join that was the
/// whole of the fiber's work, which is what lets a group with nothing after
/// it go early.
fn around(rejoin: Option<Rejoin>, wrap: impl Fn(Rc<Desc>) -> Rc<Desc> + 'static) -> Option<Rejoin> {
    Some(Rc::new(move |done| {
        wrap(match &rejoin {
            Some(inner) => inner(done),
            None => done,
        })
    }))
}

/// A lazy sequence has no length to count — `naturals` would never finish —
/// so refusing it is right. But the reader who wrote `length (map …)` is one
/// call from what they wanted, and the message may as well say which.
fn lazy_hint(v: &Value) -> &'static str {
    match v {
        Value::Record { ty, .. } if ty.starts_with("list/") || ty.contains("/list/") => {
            " — a lazy sequence becomes a list with list/to_list"
        }
        _ => "",
    }
}

/// The wake time of a fiber parked on a pool: no clock reaches it, so only a
/// take or give by another fiber, or the scheduler finding every fiber
/// parked, moves it.
const PARKED: u64 = u64::MAX;

/// What an effect answers when the system would not do it: the reason, which
/// `std/os` and `std/net` turn into the types they declare. A builtin cannot
/// name a type a program declares.
#[cold]
fn refused(reason: String) -> Value {
    Value::Refused(Text::from(reason))
}

/// What ends a program whose every fiber waits on a pool. No fiber is left to
/// give or take, so none of them would ever run again.
#[cold]
fn stuck(waiting: &Desc) -> RuntimeError {
    let message = match innermost(waiting) {
        Desc::PoolGive(..) => "a give to a full pool that no fiber is left to take from",
        _ => "a take from an empty pool that no fiber is left to give to",
    };
    RuntimeError { at: None, message: message.to_string(), span: Span::at(0, 0) }
}

/// A pool by the handle `std/pool` keeps in its record, which only `make` can
/// have made.
fn pool_at(pools: &mut [Pool], handle: i64) -> &mut Pool {
    let at = usize::try_from(handle).expect("a pool's handle counts from zero");
    &mut pools[at]
}

impl<'a> Interp<'a> {
    fn pool_make(&self, n: i64) -> Value {
        let mut pools = self.pools.borrow_mut();
        pools.push(Pool { cap: usize::try_from(n).unwrap_or(0), items: Vec::new() });
        Value::int((pools.len() - 1) as i64)
    }

    /// The value a take answers, or `None` while the pool is empty. The last
    /// value given is the one taken.
    fn pool_take(&self, handle: i64) -> Option<Value> {
        let taken = pool_at(&mut self.pools.borrow_mut(), handle).items.pop()?;
        self.pool_moved.set(true);
        Some(taken)
    }

    /// Whether the value went in, which it does not while the pool is full.
    fn pool_give(&self, handle: i64, v: &Value) -> bool {
        let mut pools = self.pools.borrow_mut();
        let pool = pool_at(&mut pools, handle);
        if pool.items.len() >= pool.cap {
            return false;
        }
        pool.items.push(v.clone());
        self.pool_moved.set(true);
        true
    }
}
