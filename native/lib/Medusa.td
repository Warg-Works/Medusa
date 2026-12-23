// Generic MLIR operations that carry Medusa checks and source provenance.
include "mlir/IR/OpBase.td"

def Medusa_Dialect : Dialect {
  let name = "medusa";
  let cppNamespace = "::medusa";
}

class MedusaOp<string mnemonic, list<Trait> traits = []>
    : Op<Medusa_Dialect, mnemonic, traits>;

// The true successor is the only edge on which the guard holds.
def Medusa_Guard : MedusaOp<"guard", [Terminator]> {
  let arguments = (ins I1:$condition, StrAttr:$id);
  let successors = (successor AnySuccessor:$success, AnySuccessor:$failure);
}

// The actual access carries the same ID; the guard claims here are not evidence.
def Medusa_Access : MedusaOp<"access"> {
  let arguments = (ins StrAttr:$id, StrAttr:$region, StrAttr:$kind,
                       StrArrayAttr:$guards);
}

// M1 traps report the index and array length as two i64 values.
def Medusa_Trap : MedusaOp<"trap", [Terminator]> {
  let arguments = (ins I64:$index, I64:$length, StrAttr:$check, StrAttr:$text,
                       StrAttr:$file, I32Attr:$line, I32Attr:$column,
                       DenseI32ArrayAttr:$kinds);
}
