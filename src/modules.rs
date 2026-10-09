use crate::{
    Error, Location, Program,
    builtins::is_builtin,
    checker,
    parser::{Access, Expr, ExprKind, Statement, StatementKind, parse_module},
    types::Type,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::Read,
    path::Path,
};

const MAX_SOURCE_BYTES: usize = 16 * 1024 * 1024;

/// A source and its stable identity. Return the same name for aliases of one
/// module so its nominal types remain identical and import cycles are detected.
pub struct ModuleSource {
    pub name: String,
    pub text: String,
}

/// Parse an entry point with an explicit loader. The callback receives the
/// importing source's identity and the requested path; no filesystem access is
/// performed by this API. Imported files may contain only definitions/imports.
///
/// ```
/// use robo_lang::{ModuleSource, parse_with_loader, simulate};
/// let program = parse_with_loader(
///     ModuleSource { name: "main.robo".into(), text:
///         "import \"motion.robo\" as motion; motion::advance(2m);".into() },
///     |_, path| match path {
///         "motion.robo" => Ok(ModuleSource { name: path.into(), text:
///             "fn advance(d: distance) { move(d); }".into() }),
///         _ => Err("module not found".into()),
///     },
/// )?;
/// assert_eq!(simulate(&program, 100)?.robot.x, 2.0);
/// # Ok::<(), robo_lang::Error>(())
/// ```
pub fn parse_with_loader(
    entry: ModuleSource,
    loader: impl FnMut(&str, &str) -> Result<ModuleSource, String>,
) -> Result<Program, Error> {
    let source = entry.name.clone();
    let mut compiler = Compiler {
        loader,
        program: Program {
            source: Some(source.clone()),
            statements: Vec::new(),
            functions: BTreeMap::new(),
            structures: BTreeMap::new(),
            enumerations: BTreeMap::new(),
        },
        loaded: HashMap::new(),
        visiting: HashSet::new(),
        bytes: 0,
        tokens: 0,
    };
    compiler.load(entry, "", 0, Location { line: 1, column: 1 }, &source)?;
    checker::check(&mut compiler.program).map_err(|e| e.in_source(Some(&source)))?;
    Ok(compiler.program)
}

/// Read an entry file and imports relative to each importing file. Canonical
/// filesystem paths identify modules, including symlink and relative aliases.
pub fn parse_file(path: impl AsRef<Path>) -> Result<Program, Error> {
    let path = path.as_ref();
    let entry = read_source(path).map_err(|message| {
        Error::new(Location { line: 1, column: 1 }, message)
            .in_source(Some(&path.to_string_lossy()))
    })?;
    parse_with_loader(entry, |importer, requested| {
        let parent = Path::new(importer).parent().unwrap_or(Path::new("."));
        read_source(&parent.join(requested))
    })
}

fn read_source(path: &Path) -> Result<ModuleSource, String> {
    let canonical = path
        .canonicalize()
        .map_err(|e| format!("cannot load '{}': {e}", path.display()))?;
    let mut text = String::new();
    std::fs::File::open(&canonical)
        .and_then(|file| {
            file.take((MAX_SOURCE_BYTES + 1) as u64)
                .read_to_string(&mut text)
        })
        .map_err(|e| format!("cannot load '{}': {e}", path.display()))?;
    Ok(ModuleSource {
        name: canonical
            .to_str()
            .ok_or("module file paths must be valid UTF-8")?
            .to_owned(),
        text,
    })
}

type Exports = HashMap<String, String>;
struct Compiler<L> {
    loader: L,
    program: Program,
    loaded: HashMap<String, Exports>,
    visiting: HashSet<String>,
    bytes: usize,
    tokens: usize,
}

impl<L: FnMut(&str, &str) -> Result<ModuleSource, String>> Compiler<L> {
    fn load(
        &mut self,
        source: ModuleSource,
        prefix: &str,
        depth: usize,
        site: Location,
        importer: &str,
    ) -> Result<Exports, Error> {
        let fail = |message| Error::new(site, message).in_source(Some(importer));
        if source.name.is_empty() {
            return Err(fail("module identity must not be empty"));
        }
        if self.visiting.contains(&source.name) {
            return Err(fail("cyclic import is not supported"));
        }
        if let Some(exports) = self.loaded.get(&source.name) {
            return Ok(exports.clone());
        }
        if depth >= 32 {
            return Err(fail("import nesting exceeds 32"));
        }
        if self.loaded.len() + self.visiting.len() >= 64 {
            return Err(fail("program exceeds 64 modules"));
        }
        self.bytes = self.bytes.saturating_add(source.text.len());
        if self.bytes > MAX_SOURCE_BYTES {
            return Err(fail("program sources exceed 16 MiB"));
        }
        let mut parsed = parse_module(&source.text).map_err(|e| e.in_source(Some(&source.name)))?;
        self.tokens += parsed.tokens;
        if self.tokens > 100_000 {
            return Err(fail("program exceeds 100000 tokens across modules"));
        }
        if depth > 0 {
            if let Some(statement) = parsed.program.statements.first() {
                return Err(Error::new(
                    statement.location,
                    "imported modules may contain only functions, structs, enums, and imports",
                )
                .in_source(Some(&source.name)));
            }
        }
        let exports: Exports = parsed
            .program
            .functions
            .keys()
            .chain(parsed.program.structures.keys())
            .chain(parsed.program.enumerations.keys())
            .map(|name| (name.clone(), qualified(prefix, name)))
            .collect();
        let mut exports = exports;
        for (name, enumeration) in &parsed.program.enumerations {
            for variant in enumeration.variants.keys() {
                let path = format!("{name}::{variant}");
                exports.insert(path.clone(), qualified(prefix, &path));
            }
        }
        let mut aliases = HashSet::new();
        for import in &parsed.imports {
            if !aliases.insert(import.alias.clone())
                || exports.contains_key(&import.alias)
                || is_builtin(&import.alias)
                || matches!(
                    import.alias.as_str(),
                    "number" | "bool" | "string" | "distance" | "duration" | "angle"
                )
            {
                return Err(Error::new(
                    import.location,
                    format!(
                        "import alias '{}' conflicts with an existing name",
                        import.alias
                    ),
                )
                .in_source(Some(&source.name)));
            }
        }
        self.visiting.insert(source.name.clone());
        let mut namespaces = HashMap::new();
        for import in parsed.imports {
            let child = (self.loader)(&source.name, &import.path).map_err(|message| {
                Error::new(
                    import.location,
                    format!("cannot import '{}': {message}", import.path),
                )
                .in_source(Some(&source.name))
            })?;
            let child_exports = self.load(
                child,
                &qualified(prefix, &import.alias),
                depth + 1,
                import.location,
                &source.name,
            )?;
            namespaces.insert(import.alias, child_exports);
        }
        let resolver = Resolver {
            prefix,
            exports: &exports,
            namespaces: &namespaces,
        };
        let resolved = (|| {
            for definition in parsed.program.structures.values_mut() {
                definition.source = Some(source.name.clone());
                for (_, kind) in &mut definition.fields {
                    resolver.kind(kind, definition.location)?;
                }
            }
            for enumeration in parsed.program.enumerations.values_mut() {
                enumeration.source = Some(source.name.clone());
                for kind in enumeration.variants.values_mut().flatten() {
                    resolver.kind(kind, enumeration.location)?;
                }
            }
            for function in parsed.program.functions.values_mut() {
                function.source = Some(source.name.clone());
                for (_, kind) in &mut function.parameters {
                    resolver.kind(kind, function.location)?;
                }
                resolver.kind(&mut function.return_type, function.location)?;
                resolver.statements(&mut function.body)?;
            }
            resolver.statements(&mut parsed.program.statements)
        })();
        resolved.map_err(|e| e.in_source(Some(&source.name)))?;
        for (name, definition) in parsed.program.structures {
            self.program
                .structures
                .insert(qualified(prefix, &name), definition);
        }
        for (name, function) in parsed.program.functions {
            self.program
                .functions
                .insert(qualified(prefix, &name), function);
        }
        for (name, enumeration) in parsed.program.enumerations {
            self.program
                .enumerations
                .insert(qualified(prefix, &name), enumeration);
        }
        if depth == 0 {
            self.program.statements = parsed.program.statements;
        }
        self.visiting.remove(&source.name);
        self.loaded.insert(source.name, exports.clone());
        Ok(exports)
    }
}

fn qualified(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.into()
    } else {
        format!("{prefix}::{name}")
    }
}

struct Resolver<'a> {
    prefix: &'a str,
    exports: &'a Exports,
    namespaces: &'a HashMap<String, Exports>,
}
impl Resolver<'_> {
    fn symbol(&self, name: &mut String, location: Location) -> Result<(), Error> {
        if let Some(resolved) = self.exports.get(name) {
            *name = resolved.clone();
        } else if let Some((alias, item)) = name.split_once("::") {
            // An enum type occupies its own variant namespace, including
            // unknown variants that the checker will diagnose precisely.
            if let Some(local) = self.exports.get(alias) {
                *name = format!("{local}::{item}");
                return Ok(());
            }
            let namespace = self
                .namespaces
                .get(alias)
                .ok_or_else(|| Error::new(location, format!("unknown module alias '{alias}'")))?;
            *name = namespace.get(item).cloned().ok_or_else(|| {
                Error::new(location, format!("module '{alias}' has no export '{item}'"))
            })?;
        } else if !is_builtin(name) {
            // Unknown names stay in their own module; they cannot accidentally
            // bind to an unrelated function/type in the entry file.
            *name = qualified(self.prefix, name);
        }
        Ok(())
    }
    fn kind(&self, kind: &mut Type, location: Location) -> Result<(), Error> {
        match kind {
            Type::Named(name) => self.symbol(name, location)?,
            Type::Applied(name, arguments) => {
                self.symbol(name, location)?;
                for kind in arguments {
                    self.kind(kind, location)?;
                }
            }
            Type::Array(inner) => self.kind(inner, location)?,
            _ => (),
        }
        Ok(())
    }
    fn expr(&self, expr: &mut Expr) -> Result<(), Error> {
        match &mut expr.kind {
            ExprKind::Variant(name, types) => {
                self.symbol(name, expr.location)?;
                for kind in types {
                    self.kind(kind, expr.location)?;
                }
            }
            ExprKind::Call(name, types, arguments) => {
                self.symbol(name, expr.location)?;
                for kind in types {
                    self.kind(kind, expr.location)?;
                }
                for argument in arguments {
                    self.expr(argument)?;
                }
            }
            ExprKind::Construct(name, types, fields) => {
                self.symbol(name, expr.location)?;
                for kind in types {
                    self.kind(kind, expr.location)?;
                }
                for (_, value) in fields {
                    self.expr(value)?;
                }
            }
            ExprKind::If(condition, then_value, else_value) => {
                self.expr(condition)?;
                self.expr(then_value)?;
                self.expr(else_value)?;
            }
            ExprKind::Match(subject, arms) => {
                self.expr(subject)?;
                for arm in arms {
                    if let Some(path) = &mut arm.variant {
                        self.symbol(path, arm.location)?;
                    }
                    self.expr(&mut arm.value)?;
                }
            }
            ExprKind::Array(values) => {
                for value in values {
                    self.expr(value)?;
                }
            }
            ExprKind::Field(value, _)
            | ExprKind::Negate(value)
            | ExprKind::Positive(value)
            | ExprKind::Not(value) => self.expr(value)?,
            ExprKind::Index(left, right) | ExprKind::Binary(left, _, right) => {
                self.expr(left)?;
                self.expr(right)?;
            }
            _ => (),
        }
        Ok(())
    }
    fn statements(&self, statements: &mut [Statement]) -> Result<(), Error> {
        for statement in statements {
            match &mut statement.kind {
                StatementKind::Let(_, annotation, expr) => {
                    if let Some(kind) = annotation {
                        self.kind(kind, statement.location)?;
                    }
                    self.expr(expr)?;
                }
                StatementKind::Assign(place, expr) => {
                    for access in &mut place.accesses {
                        if let Access::Index(index, _) = access {
                            self.expr(index)?;
                        }
                    }
                    self.expr(expr)?;
                }
                StatementKind::Repeat(expr, body)
                | StatementKind::While(expr, body)
                | StatementKind::For(_, expr, body) => {
                    self.expr(expr)?;
                    self.statements(body)?;
                }
                StatementKind::If(expr, left, right) => {
                    self.expr(expr)?;
                    self.statements(left)?;
                    self.statements(right)?;
                }
                StatementKind::Match(expr, arms) => {
                    self.expr(expr)?;
                    for arm in arms {
                        if let Some(path) = &mut arm.variant {
                            self.symbol(path, arm.location)?;
                        }
                        self.statements(&mut arm.body)?;
                    }
                }
                StatementKind::Command(_, expr) | StatementKind::Evaluate(expr) => {
                    self.expr(expr)?
                }
                StatementKind::Call(name, types, arguments) => {
                    self.symbol(name, statement.location)?;
                    for kind in types {
                        self.kind(kind, statement.location)?;
                    }
                    for argument in arguments {
                        self.expr(argument)?;
                    }
                }
                StatementKind::Return(Some(expr)) => self.expr(expr)?,
                _ => (),
            }
        }
        Ok(())
    }
}
