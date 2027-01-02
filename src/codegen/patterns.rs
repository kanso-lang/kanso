// Patterns, and the `%parsed` values they read and build: matching a
// parameter against a pattern, returning a parsed record,
// packing a constructor's arguments and the checks a type set needs. Read
// with include! right after emit.rs, so the methods stay in the codegen
// module.

impl<'a> Backend<'a> {
    /// Inferred value set for field `at` of a carried record type `ty`.
    fn carried_field_set(&self, ty: &str, at: usize, fallback: Set) -> Set {
        if self.inference.handed_out(ty) {
            return fallback;
        }
        let Some(idx) = self.program.types.iter().position(|t| t.name == ty) else {
            return fallback;
        };
        match self.inference.type_fields.get(idx).and_then(|fs| fs.get(at)).copied() {
            Some(s) if s != 0 => s,
            _ => fallback,
        }
    }

    /// Match a pattern against a `%parsed` parameter. The `(ty ...)` arm binds
    /// the fields straight from the struct, with no heap read. A type set aside
    /// has other values in its slot, and every other pattern matches those.
    fn emit_parsed_pattern(
        &mut self,
        f: &mut FnEmit,
        status: &str,
        int_word: &str,
        pattern: &Pattern,
        fail: &str,
        ty: &str,
    ) -> Result<(), String> {
        let aside = self.escape.aside(ty);
        if let Pattern::Ctor { ty: pty, fields, whole } = pattern {
            if pty == ty {
                // One test says the words are the record.
                if aside {
                    self.emit_aside_test(f, status, "ult", fail);
                }
                let (int_at, value_at) = self.packed_order(ty);
                let w0 = inline_tag(f, status);
                let w1 = inline_payload(f, status);
                let (post, posp, vtag, w1) = unpack_words(f, &w0, &w1, int_word);
                let int_set = self.carried_field_set(ty, int_at, infer::ANY_INT) & infer::ANY_INT;
                let int_set = if int_set == 0 { infer::ANY_INT } else { int_set };
                let val_set = self.carried_field_set(ty, value_at, TOP);
                let posa = f.tmp();
                f.line_fmt(format_args!("{posa} = insertvalue %KValue undef, i64 {post}, 0"));
                let poskv = f.tmp();
                f.line_fmt(format_args!("{poskv} = insertvalue %KValue {posa}, i64 {posp}, 1"));
                f.record(&poskv, int_set);
                f.known_words.insert(poskv.to_string(), (post, posp));
                self.emit_pattern_known(f, &poskv, &fields[int_at], fail, int_set)?;
                let va = f.tmp();
                f.line_fmt(format_args!("{va} = insertvalue %KValue undef, i64 {vtag}, 0"));
                let vkv = f.tmp();
                f.line_fmt(format_args!("{vkv} = insertvalue %KValue {va}, i64 {w1}, 1"));
                f.record(&vkv, val_set);
                f.known_words.insert(vkv.to_string(), (vtag, w1));
                self.emit_pattern_known(f, &vkv, &fields[value_at], fail, val_set)?;
                if let Some(named) = whole {
                    f.bind(&named.0, status);
                }
                return Ok(());
            }
        }
        if aside {
            self.emit_aside_test(f, status, "uge", fail);
            let other = self.set_aside(f, status);
            if let Some(slot) = status.strip_suffix('s') {
                f.aside_in.insert(other.clone(), (slot.to_string(), ty.to_string()));
            }
            return self.emit_pattern_known(f, &other, pattern, fail, TOP);
        }
        self.emit_pattern_known(f, status, pattern, fail, TOP)
    }

    /// Goes on when the first word compares with `ASIDE` as `test` says, and
    /// to `fail` when it does not.
    fn emit_aside_test(&self, f: &mut FnEmit, status: &str, test: &str, fail: &str) {
        let w0 = inline_tag(f, status);
        let is = f.tmp();
        f.line_fmt(format_args!("{is} = icmp {test} i64 {w0}, {ASIDE}"));
        let cont = f.label();
        f.line_fmt(format_args!("br i1 {is}, label %{cont}, label %{fail}"));
        f.start_block(&cont);
    }

    /// The value a by-value slot's first two words hold when they are not the
    /// record: the words with the mark taken off. Where they are the record
    /// it is the value field.
    fn set_aside(&self, f: &mut FnEmit, status: &str) -> String {
        let w0 = inline_tag(f, status);
        let tag = f.tmp();
        f.line_fmt(format_args!("{tag} = and i64 {w0}, 255"));
        let value = f.tmp();
        f.line_fmt(format_args!("{value} = insertvalue %KValue {status}, i64 {tag}, 0"));
        value.to_string()
    }

    /// The three words of a boxed value bound for a slot or an answer of `ty`.
    fn words_of(&self, f: &mut FnEmit, value: &str, ty: &str) -> (String, String, String) {
        let back = self.escape.int_last(ty);
        match self.escape.aside(ty) {
            true => aside_words(f, value, self.type_ids[ty], back),
            false => boxed_words(f, value, back),
        }
    }

    /// A field of a record held by value, read from its words. Reading it
    /// the general way builds the record on the heap and asks the runtime
    /// for the field by name. A name that is not one of
    /// the type's two fields is left to that read, which is what says so.
    ///
    /// Words an aside type's slot holds may be another value's, so those are
    /// asked first, and what is not the record gets the runtime's read.
    fn emit_parsed_field(
        &mut self,
        f: &mut FnEmit,
        record: &str,
        name: &str,
        span: Span,
    ) -> Option<String> {
        let (ty, _, back) = f.parsed_as(record)?;
        let decl = self.program.types.iter().find(|t| t.name == ty)?;
        let at = decl.fields.iter().position(|(field, _, _)| field == name)?;
        let aside = self.escape.aside(&ty);
        let (own, other, joined) = (f.label(), f.label(), f.label());
        if aside {
            let first = f.tmp();
            f.line_fmt(format_args!("{first} = extractvalue %parsed {record}, 0"));
            let is = f.tmp();
            f.line_fmt(format_args!("{is} = icmp ult i64 {first}, {ASIDE}"));
            f.line_fmt(format_args!("br i1 {is}, label %{own}, label %{other}"));
            f.start_block(&own);
        }
        let w0 = f.tmp();
        f.line_fmt(format_args!("{w0} = extractvalue %parsed {record}, 0"));
        let w1 = f.tmp();
        f.line_fmt(format_args!("{w1} = extractvalue %parsed {record}, 1"));
        let (tag, word) = if (at == 1) == back {
            // The int: its tag sits above the value's.
            let w2 = f.tmp();
            f.line_fmt(format_args!("{w2} = extractvalue %parsed {record}, 2"));
            let tag = f.tmp();
            f.line_fmt(format_args!("{tag} = lshr i64 {w0}, 8"));
            (tag.to_string(), w2.to_string())
        } else {
            let tag = f.tmp();
            f.line_fmt(format_args!("{tag} = and i64 {w0}, 255"));
            (tag.to_string(), w1.to_string())
        };
        let a = f.tmp();
        f.line_fmt(format_args!("{a} = insertvalue %KValue undef, i64 {tag}, 0"));
        let v = f.tmp();
        f.line_fmt(format_args!("{v} = insertvalue %KValue {a}, i64 {word}, 1"));
        if !aside {
            f.record(&v, TOP);
            return Some(v.to_string());
        }
        f.line_fmt(format_args!("br label %{joined}"));
        f.start_block(&other);
        let word = f.tmp();
        f.line_fmt(format_args!("{word} = extractvalue %parsed {record}, 0"));
        let tag = f.tmp();
        f.line_fmt(format_args!("{tag} = and i64 {word}, 255"));
        let half = f.tmp();
        f.line_fmt(format_args!("{half} = insertvalue %KValue undef, i64 {tag}, 0"));
        let payload = f.tmp();
        f.line_fmt(format_args!("{payload} = extractvalue %parsed {record}, 1"));
        let value = f.tmp();
        f.line_fmt(format_args!("{value} = insertvalue %KValue {half}, i64 {payload}, 1"));
        let (label, _) = self.intern(&format!("{name}\0"));
        self.stamp_site(f, span);
        let asked = f.tmp();
        f.line_fmt(format_args!(
            "{asked} = call %KValue @k_b_field(%KValue {value}, ptr @{label})"
        ));
        f.line_fmt(format_args!("br label %{joined}"));
        f.start_block(&joined);
        let read = f.tmp();
        f.line_fmt(format_args!("{read} = phi %KValue [ {v}, %{own} ], [ {asked}, %{other} ]"));
        f.record(&read, TOP);
        Some(read.to_string())
    }

    /// Which of a packed type's two fields is the int and which the value.
    fn packed_order(&self, ty: &str) -> (usize, usize) {
        if self.escape.int_last(ty) {
            (1, 0)
        } else {
            (0, 1)
        }
    }

    /// Return a KValue in the current function's ABI shape. A `%parsed`-returning
    /// function builds its record tails directly, so what reaches here as a
    /// value is a record a group that stays boxed handed back, as a module's
    /// bare overload space does when a local name is also an import's, or
    /// another value a type set aside carries. That record's words are read
    /// off it (#2432).
    ///
    /// A `%KValue` function can be handed a register-returned record to
    /// return: a thunk site is emitted outside the analysis that gives a tail
    /// caller its callee's return shape, so its tail call comes back `%parsed`
    /// and is boxed here.
    fn emit_ret(&self, f: &mut FnEmit, value: &str) {
        let built = f.built_as(value);
        let set = f.set_of(value);
        let value = release_cells(f, value);
        let aside = match f.ret_ty == "%parsed" && !f.is_parsed(&value) {
            true => self.escape.returns_ty(&f.group, f.arity).filter(|ty| self.escape.aside(ty)),
            false => None,
        };
        if let Some(ty) = aside {
            if let Some((slot, _)) = f.aside_in.get(&value).filter(|(_, from)| from == ty) {
                let slot = slot.clone();
                f.line_fmt(format_args!("ret %parsed {slot}"));
                return;
            }
            // A value that cannot be the record needs only the mark.
            if f.another.contains(&value) || set & (REC | infer::NAMED | infer::THUNK) == 0 {
                self.emit_set_aside(f, &value);
                return;
            }
            let (w0, w1, w2) = aside_words(f, &value, self.type_ids[ty], self.escape.int_last(ty));
            let p = parsed_of(f, &w0, &w1, &w2);
            f.line_fmt(format_args!("ret %parsed {p}"));
            return;
        }
        if f.ret_ty == "%parsed" && f.is_parsed(&value) {
            f.line_fmt(format_args!("ret %parsed {value}"));
        } else if f.ret_ty == "%parsed" {
            let back = built.unwrap_or_else(|| {
                self.escape.returns_ty(&f.group, f.arity).is_some_and(|ty| self.escape.int_last(ty))
            });
            let (w0, w1, w2) = boxed_words(f, &value, back);
            let p = parsed_of(f, &w0, &w1, &w2);
            f.line_fmt(format_args!("ret %parsed {p}"));
        } else {
            let value = self.as_value(f, &value);
            f.line_fmt(format_args!("ret %KValue {value}"));
        }
    }

    /// Return a value that is not the record in a type set aside: its tag with
    /// the mark on it and its payload, the third word zero.
    fn emit_set_aside(&self, f: &mut FnEmit, value: &str) {
        let tag = f.tmp();
        f.line_fmt(format_args!("{tag} = extractvalue %KValue {value}, 0"));
        let w0 = f.tmp();
        f.line_fmt(format_args!("{w0} = or i64 {tag}, {ASIDE}"));
        let w1 = f.tmp();
        f.line_fmt(format_args!("{w1} = extractvalue %KValue {value}, 1"));
        let p = parsed_of(f, &w0, &w1, "0");
        f.line_fmt(format_args!("ret %parsed {p}"));
    }

    /// A direct construction of the register-returnable type a callee slot
    /// carries may cross the boundary packed; anything else in such a slot is
    /// already %parsed (a returnable call's result) by the analysis.
    fn packed_arg_fields<'e>(
        &self,
        callee: &str,
        arity: usize,
        i: usize,
        arg: &'e Expr,
    ) -> Option<&'e [Expr]> {
        let ty = self.escape.carries_ty(callee, arity, i)?;
        if let Expr::App { head, args, piped: false, .. } = arg {
            if matches!(head.as_ref(), Expr::Ident(n, _, _) if n == ty)
                && Some(&args.len()) == self.escape.field_count.get(ty).as_ref().map(|v| *v)
            {
                return Some(args);
            }
        }
        None
    }

    /// Pack a register-returnable construction into its by-value form for an
    /// argument position: same two words the tail form uses, yielded as a
    /// temp instead of returned.
    fn emit_packed_arg(
        &mut self,
        f: &mut FnEmit,
        args: &[Expr],
        ty: &str,
    ) -> Result<String, String> {
        // The fields are evaluated as written, whichever is the int.
        let first = self.emit_expr(f, &args[0])?;
        let second = self.emit_expr(f, &args[1])?;
        let back = self.escape.int_last(ty);
        let (pos, value) = if back { (second, first) } else { (first, second) };
        let pid = self.type_ids[ty];
        let (w0, w1, w2) = pack_words(f, &pos, &value);
        let p = parsed_of(f, &w0, &w1, &w2);
        f.record_parsed(&p, ty, pid, back);
        Ok(p.to_string())
    }

    /// Build a register-returnable record in tail position as a by-value
    /// `%parsed`. The three words hold `(pos.tag << 8 | value.tag,
    /// value.payload, pos.payload)`.
    fn emit_parsed_construction(
        &mut self,
        f: &mut FnEmit,
        ty: &str,
        args: &[Expr],
    ) -> Result<(), String> {
        let first = self.emit_expr(f, &args[0])?;
        let second = self.emit_expr(f, &args[1])?;
        let (pos, value) = if self.escape.int_last(ty) { (second, first) } else { (first, second) };
        let (w0, w1, w2) = pack_words(f, &pos, &value);
        let p = parsed_of(f, &w0, &w1, &w2);
        f.line_fmt(format_args!("ret %parsed {p}"));
        Ok(())
    }

    fn emit_pattern_known(
        &mut self,
        f: &mut FnEmit,
        value: &str,
        pattern: &Pattern,
        fail: &str,
        known: Set,
    ) -> Result<(), String> {
        let check = |backend: &mut Backend, f: &mut FnEmit, call: String| {
            let c = f.tmp();
            f.predicate(&c, call);
            let b = f.tmp();
            f.line_fmt(format_args!("{b} = icmp ne i64 {c}, 0"));
            let ok = f.label();
            f.line_fmt(format_args!("br i1 {b}, label %{ok}, label %{fail}"));
            f.start_block(&ok);
            let _ = backend;
        };
        let branch_i1 = |f: &mut FnEmit, cond: String| {
            let ok = f.label();
            f.line_fmt(format_args!("br i1 {cond}, label %{ok}, label %{fail}"));
            f.start_block(&ok);
        };
        let tag_is = |f: &mut FnEmit, value: &str, tag: i64| {
            let t = inline_tag(f, value);
            let b = f.tmp();
            f.line_fmt(format_args!("{b} = icmp eq i64 {t}, {tag}"));
            b
        };
        match pattern {
            Pattern::IntLit(n, _) if i64::try_from(n).is_err() => {
                let (name, len) = self.intern(&n.to_string());
                check(
                    self,
                    f,
                    format!("call i64 @k_check_big_lit(%KValue {value}, ptr @{name}, i64 {len})"),
                );
            }
            Pattern::IntLit(n, _) => {
                let is_int = tag_is(f, value, 0);
                let payload = inline_payload(f, value);
                let eq = f.tmp();
                f.line_fmt(format_args!("{eq} = icmp eq i64 {payload}, {n}"));
                let both = f.tmp();
                f.line_fmt(format_args!("{both} = and i1 {is_int}, {eq}"));
                branch_i1(f, both.to_string());
            }
            Pattern::StrLit(s, _) => {
                let (name, len) = self.intern(s);
                check(
                    self,
                    f,
                    format!("call i64 @k_check_str(%KValue {value}, ptr @{name}, i64 {len})"),
                );
            }
            Pattern::Nullary(name, _) => {
                let tag = match name.as_str() {
                    "true" => K_TRUE,
                    "false" => K_FALSE,
                    "done" => K_DONE,
                    _ => K_NONE,
                };
                let b = tag_is(f, value, tag);
                branch_i1(f, b.to_string());
            }
            Pattern::Wildcard(_) => {}
            Pattern::Var(name, _) => {
                f.bind(name, value);
                f.record(value, known);
            }
            Pattern::Annotated { name, ty, .. } => {
                if ty.ends_with("[]") {
                    check(self, f, format!("call i64 @k_check_tag(%KValue {value}, i64 9)"));
                    f.bind(name, value);
                    return Ok(());
                }
                if ty.contains('[') {
                    check(self, f, format!("call i64 @k_check_tag(%KValue {value}, i64 10)"));
                    f.bind(name, value);
                    return Ok(());
                }
                // a typeset matches when any member does: OR the members'
                // checks and branch once. A plain annotation is the same
                // shape with one member.
                let members = match self.typesets.get(ty.as_str()) {
                    Some(members) => members.clone(),
                    None => vec![ty.to_string()],
                };
                let mut acc: Option<String> = None;
                for member in &members {
                    let call = self.type_check_call(value, member)?;
                    let c = f.tmp();
                    f.predicate(&c, call);
                    acc = Some(match acc {
                        None => c.to_string(),
                        Some(prev) => {
                            let o = f.tmp();
                            f.line_fmt(format_args!("{o} = or i64 {prev}, {c}"));
                            o.to_string()
                        }
                    });
                }
                let combined = acc.expect("an annotation names at least one type");
                let b = f.tmp();
                f.line_fmt(format_args!("{b} = icmp ne i64 {combined}, 0"));
                branch_i1(f, b.to_string());
                f.bind(name, value);
            }
            Pattern::Ctor { ty, fields, whole } => {
                if ty == crate::ast::REFUSED {
                    // the reason is the payload, a string under another tag
                    check(self, f, self.type_check_call(value, ty)?);
                    let reason = f.tmp();
                    f.line_fmt(format_args!("{reason} = insertvalue %KValue {value}, i64 6, 0"));
                    f.record(&reason, STR);
                    self.emit_pattern_known(f, &reason, &fields[0], fail, STR)?;
                    if let Some(named) = whole {
                        f.bind(&named.0, value);
                    }
                    return Ok(());
                }
                let id = *self
                    .type_ids
                    .get(ty.as_str())
                    .ok_or_else(|| format!("native backend: unknown type `{ty}`"))?;
                check(
                    self,
                    f,
                    format!(
                        "call i64 @k_check_rec_fast(%KValue {value}, i64 {id}, i64 {})",
                        fields.len()
                    ),
                );
                for (i, field) in fields.iter().enumerate() {
                    let fv = f.tmp();
                    f.line_fmt(format_args!(
                        "{fv} = call %KValue @k_field_fast(%KValue {value}, i64 {i})"
                    ));
                    let fset = match ty.as_str() {
                        "entry" => TOP,
                        _ => self.carried_field_set(ty, i, TOP),
                    };
                    f.record(&fv, fset);
                    self.emit_pattern_known(f, &fv, field, fail, fset)?;
                }
                // the as-pattern's name takes the value that matched, so an
                // arm answering it hands back what it was given
                if let Some(named) = whole {
                    f.bind(&named.0, value);
                }
            }
            Pattern::Keyed { .. } => {
                return Err("native backend: keyed patterns are slice 2".to_string())
            }
        }
        Ok(())
    }

    /// Constructor enforcement for multi-member field typesets: a field value
    /// matching no member is a defect.
    fn emit_typeset_checks(
        &mut self,
        f: &mut FnEmit,
        name: &str,
        emitted: &[String],
    ) -> Result<(), String> {
        let Some(decl) = self.program.types.iter().find(|t| t.name == name) else {
            return Ok(());
        };
        let fields = decl.fields.clone();
        for ((field, tys, _), value) in fields.iter().zip(emitted) {
            if tys.len() < 2 {
                continue;
            }
            let mut matched: Option<String> = None;
            for member in tys {
                let call = self.member_check_call(value, member)?;
                let c = f.tmp();
                f.line_fmt(format_args!("{c} = {call}"));
                let b = f.tmp();
                f.line_fmt(format_args!("{b} = icmp ne i64 {c}, 0"));
                matched = Some(match matched {
                    None => b.to_string(),
                    Some(prev) => {
                        let t = f.tmp();
                        f.line_fmt(format_args!("{t} = or i1 {prev}, {b}"));
                        t.to_string()
                    }
                });
            }
            let matched = matched.expect("a typeset has members");
            let die = f.label();
            let ok = f.label();
            f.line_fmt(format_args!("br i1 {matched}, label %{ok}, label %{die}"));
            f.start_block(&die);
            let msg = format!("field `{field}` of `{name}` takes {}\0", tys.join(" "));
            let (m, _) = self.intern(&msg);
            f.line_fmt(format_args!("call void @k_die(ptr @{m})"));
            f.line("unreachable");
            f.start_block(&ok);
        }
        Ok(())
    }

    /// A field typeset's member resolves exactly as a parameter annotation
    /// does; keeping one resolver is what stops the two drifting apart.
    fn member_check_call(&self, value: &str, member: &str) -> Result<String, String> {
        self.type_check_call(value, member)
    }

    fn field_count(&self, ty: &str) -> Result<usize, String> {
        self.program
            .types
            .iter()
            .find(|t| t.name == ty)
            .map(|t| t.fields.len())
            .ok_or_else(|| format!("native backend: unknown type `{ty}`"))
    }
}
