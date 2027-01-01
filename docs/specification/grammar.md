# Core grammar (A)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### Appendix A. Core grammar

EBNF uses quotes for terminals, `|` for alternatives, brackets for optional elements and braces for zero or more repetitions. `NL`, `INDENT` and `DEDENT` follow 1.1. `ID`, `NUMBER`, `STRING` and `DOC` denote identifiers, numeric literals, strings and documentation blocks. `EOF` ends the file. `True`, `False` and `None` are literals. A contextual keyword is an `ID` outside its keyword position, as in `x.to(device)` or `write: T`. An access word or `copy` is in its keyword position only when what it describes follows, on the same line or a later one in the brackets. So `(read, write) => read + write` has two parameters, `(write a) => 1` has one with an access, and `a[write to n]` begins at a variable `write`. Directly in the brackets after a name, `write (` begins a call in the tree, with or without a space before the parenthesis, and the parentheses can also hold a type. Only one unnamed argument without a comma or a comprehension can be such a type. When name resolution finds that the brackets hold type arguments, a leading `write` with one unnamed argument, as in `G[write (T)]`, states the access of the type that follows, including its `?` and the rest of a union. Section 1.1 limits this for `to` and `step`.

```ebnf
file          = { item } EOF
item          = annotations ( [ visibility ] declaration | visibility item_suite )
item_suite    = ":" NL INDENT item { item } DEDENT
annotations   = [ DOC NL ] { attribute NL }
attribute     = "@" path [ arguments ]
visibility    = "public" | "private" | "internal"
access        = "read" | "write" | "owned"
path          = ID { "." ID }
names         = ID { "," ID }
declaration   = import_decl | function | data_decl | type_decl | enum_decl | impl_decl
              | "extern" STRING signature ( body | NL ) | constant NL
constant      = ID [ ":" type_expr ] "=" expression
import_decl   = ( "import" path [ "as" ID ] | "from" path "import" names ) NL
function      = [ "async" | "comptime" | "unsafe" ] signature body
signature     = "fn" ( ID [ generic_list ] parameters | "main" entry_policy )
                [ "->" type_expr ] { contract }
entry_policy  = "(" "target" "=" ( "hybrid" | "cpu" | "gpu" ) ")"
body          = suite | "=" expression NL
contract      = [ NL ] "where" ( ( "return" | path ) "borrows" path { "," path }
              | "effects" names | expression )
generic_list  = "[" generic { "," generic } [ "," ] "]"
generic       = "*" ID | ID [ ":" type_expr ] [ "=" ( type_expr | expression ) ]
parameters    = "(" [ parameter { "," parameter } [ "," ] ] ")"
parameter     = "/" | "*" | { attribute } ( [ access | "copy" ] field
              | "*" ID ":" ( type_expr | "*" ID ) )
field         = ID ":" type_expr [ "=" expression ]

type_expr     = type_term { "|" type_term }
type_term     = type_atom { "+" path [ type_args ] }
type_name     = path | "shared" | "weak"
type_atom     = ( [ "dyn" ] type_name [ type_args ] | "(" type_expr ")"
              | [ access | "extern" STRING ] "fn" "(" [ param_type { "," param_type } ] ")"
                "->" type_expr ) { "?" | "??" }
param_type    = "*" ID | [ access | "copy" ] type_expr
types         = type_expr { "," type_expr }
type_args     = "[" type_arg { "," type_arg } [ "," ] "]"
type_arg      = "*" ID | "write" type_expr | [ ID "=" ] ( type_expr | shape | expression )
shape         = "(" [ dim "," [ dim { "," dim } [ "," ] ] ] ")"
dim           = [ ID ":" ] ( "?" | expression )
type_decl     = ( "alias" | "type" ) ID [ generic_list ] "=" type_expr NL
              | "type" ID [ generic_list ] ":" type_expr ":"
                NL INDENT predicate { predicate } DEDENT
predicate     = "where" expression NL { "and" expression NL }
enum_decl     = "enum" ID [ generic_list ] [ "as" type_expr ] ":"
                NL INDENT variant { variant } DEDENT
variant       = [ DOC NL ] ID [ parameters | "=" expression ] NL
data_decl     = ( "record" ID [ generic_list ] [ "inherit" types ]
              | "component" ID [ generic_list ] [ "implements" types ]
              | "trait" ID [ generic_list ] [ "requires" types ] ) member_suite
impl_decl     = "impl" [ generic_list ] path [ type_args ] "for" type_name [ type_args ]
                [ "where" expression ] member_suite
member_suite  = ":" NL INDENT member { member } DEDENT
member        = annotations [ visibility ] member_decl | "pass" NL
              | ( visibility | access | ID ) member_suite
member_decl   = [ "override" ] ( method | [ access ] field NL ) | predicate
              | data_decl | type_decl | "type" ID [ ":" type_expr ] NL | ID "=" expression NL
              | ID "=" "record" member_suite | "use" path NL
              | "include" path NL | "rename" path "as" ID NL
              | "delegate" path ( "to" ID | "as" ID ) NL
method        = [ "static" | "instance" | access ] [ "async" | "unsafe" ]
                signature ( body | NL )

suite         = ":" NL INDENT statement { statement } DEDENT
statement     = simple NL | conditional | iteration | match_stmt | scoped
              | [ binder "=" | "return" ] builder_call
              | ( binder "=" | "return" ) compound
              | binder "=" [ "async" ] [ "move" ] "fn" "(" [ binders ] ")"
                [ "->" type_expr ] suite
builder_call  = path [ type_args ] arguments suite
simple        = assignment | expression | "return" [ expression ] | "break" [ expression ]
              | "pass" | "continue" | "discard" | ( "defer" | "errdefer" ) expression
assignment    = field | target { "," target } "="
                expression { "," expression } | place assign_op expression
place         = ID { "[" [ indices ] "]" | "." ID }
target        = place | "_" | [ path ] "(" targets ")"
targets       = [ ID "=" ] target { "," [ ID "=" ] target } [ "," ]
assign_op     = "+=" | "-=" | "*=" | "/=" | "//=" | "%=" | "@=" | "**="
              | "&=" | "|=" | "^=" | "<<=" | ">>="
conditional   = "if" expression suite { "elif" expression suite } [ "else" suite ]
iteration     = ( "loop" | "while" expression ) suite
              | "for" pattern "in" expression suite
              | "parallel" "for" pattern "in" expression [ "on" path_index ]
                [ "reduce" "(" ID "," path "," expression ")" ] suite
scoped        = ( "on" path_index | "task_group" | "parallel" | "unsafe"
              | "checked" "borrow" | [ "async" ] "with" expression "as" ID ) suite
match_stmt    = match_head arm { arm } DEDENT
compound      = "loop" suite | match_head value_arm { value_arm } DEDENT
match_head    = "match" expression ":" NL INDENT
arm           = case_head suite
value_arm     = case_head "=>" expression NL
case_head     = "case" pattern [ "if" expression ]
pattern       = pattern_atom { "|" pattern_atom }
pattern_atom  = "_" | signed_num [ ( "to" | "to+" ) signed_num ]
              | STRING | "True" | "False" | "None" | path [ "(" [ patterns ] ")" ]
              | "(" patterns ")"
signed_num    = [ "-" ] NUMBER
patterns      = [ ID "=" ] pattern { "," [ ID "=" ] pattern } [ "," ]

expressions   = expression { "," expression } [ "," ]
expression    = closure | fallback [ "if" fallback "else" expression ]
fallback      = disjunction [ "??" fallback ]
disjunction   = conjunction { "or" conjunction }
conjunction   = negation { "and" negation }
negation      = "not" negation | comparison
comparison    = span { compare_op span }
compare_op    = "==" | "!=" | "<" | ">" | "<=" | ">=" | "is" [ "not" ] | [ "not" ] "in"
span          = bit_or [ ( "to" | "to+" ) bit_or [ step ] ]
step          = "step" bit_or
bit_or        = bit_xor { "|" bit_xor }
bit_xor       = bit_and { "^" bit_and }
bit_and       = shift { "&" shift }
shift         = sum_expr { ( "<<" | ">>" ) sum_expr }
sum_expr      = product { ( "+" | "-" ) product }
product       = prefix { ( "*" | "/" | "//" | "%" | "@" ) prefix }
prefix        = unary prefix | power
unary         = "+" | "-" | "~" | "move" | "await" | "spawn" | "shared"
              | "weak" | "comptime" | "borrow" [ "read" | "write" ]
power         = atom { postfix } [ "**" prefix ]
atom          = ID | literal | "(" [ expressions | generator_expr ] ")" | collection
              | "launch" path arguments "on" path_index "grid" "="
                "(" expression "," expression "," expression ")"
postfix       = arguments | "[" [ indices ] "]" | type_args | "." ID | "?." ID | "?" | "??"
literal       = NUMBER | STRING | "True" | "False" | "None"
arguments     = "(" [ argument { "," argument } [ "," ] | generator_expr ] ")"
argument      = [ ID "=" ] expression
indices       = index { "," index } [ "," ]
index         = expression | "to" [ bit_or ] [ step ] | "to+" bit_or [ step ]
              | bit_or "to" [ step ]
path_index    = path [ "[" expression "]" ]
closure       = [ "async" ] [ "move" ] ( ID | "(" [ binders ] ")" ) "=>" expression
binders       = closure_param { "," closure_param } [ "," ]
closure_param = [ access | "copy" ] binder
binder        = ID [ ":" type_expr ]
collection    = "[" [ expressions | generator_expr ] "]"
              | "{" [ expressions | pairs | generator_expr
              | expression ":" generator_expr ] "}"
pairs         = expression ":" expression { "," expression ":" expression } [ "," ]
generator_expr = expression generator { generator }
generator     = ( "for" pattern "in" fallback
              | "parallel" "for" pattern "in" fallback [ "on" path_index ] )
                { "if" fallback }
```

Context checks apply after parsing.

- Module value bindings must be constants (1.2). The executable `main` must be non-generic and unconstrained. Only that entry accepts `entry_policy`. An external signature uses the target ABI (9.1). With a body it defines an exported function, otherwise it declares a foreign one. Check parameter markers, defaults and packs under 1.5 and 2.9.
- Resolve `builder_call` under 1.21 after parsing. Inside a builder, retain expression statements as potential children through type checking. Check `add`, `finish` and UI action slots before lowering. Preserve the span of each child and its enclosing block.
- Validate members against the enclosing declaration. Records accept data, constraints and field extension directives. Components accept fields for records, dependencies and widget inputs (UI.3), methods, trait implementations and delegation. Traits accept associated requirements and methods. External `impl` blocks accept trait method bodies and associated bindings. Only traits allow bodyless methods and bare associated types. An `ID` group names a declared trait implementation. Visibility and access group headers take precedence over trait names (OOP.5.1).
- Resolve `name[...]` as type arguments for a generic declaration or indices for a value. Use parameter kinds to distinguish types, shapes and constant expressions. A rank-one shape needs a comma. An empty `[]` after a value is the dereference in 3.3. After `borrow`, the words `read` and `write` always state the access. Count each `?` in a type suffix as one optional layer. In expressions, match `?.` and `??` before `?`. Inside the brackets after a name, a `??` directly before `]`, `,`, `)` or a vertical bar is two optional layers, as in `list[int??]`. Elsewhere it is the operator. There `shared[` and `weak[` also begin a type, with or without a space before the bracket. In a call or a list inside of them they are prefixes again. A callable return type extends to the end of its type expression. Parenthesize the callable to make it optional or to add a bound. An access word directly before `fn` belongs to the callable type. Accept `+` in a type only within bounds, after a `dyn` type or after a parenthesized callable.
- In a pattern, as in an expression, `(p)` with one unnamed pattern and no comma is a group. `(p,)` is a tuple of one, and so is `(x=p)`.
- In patterns, distinguish bindings from variants and union members by name resolution. Qualify ambiguous variants. Check assignability, coverage and binding types under 1.8 and 1.13. A `case` guard ends before the suite or `=>`. Parenthesize conditionals in comprehension sources and filters.
- Apply 1.9 to associativity and evaluation. Only a slice can omit a bound. An inclusive stop must be explicit. Use `()` for unit and `(x,)` for a singleton tuple. `x = 1,` and `return a, b` are errors, because a tuple there needs parentheses. Only a place can be assigned to. A place contains no call and no `?.`.
- A declaration, an import and a documentation block cannot stand in a function body. A `where` after a signature belongs to that signature, on the same line or on the next lines at the same indentation.
