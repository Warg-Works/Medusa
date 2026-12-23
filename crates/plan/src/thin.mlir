// Generic LLVM dialect for thin.med, with slots for the Rust plan's values.
"builtin.module"() ({
  "llvm.mlir.global"() <{addr_space = 0 : i32, constant, global_type = !llvm.array<3 x i32>, linkage = #llvm.linkage<internal>, sym_name = "numbers", value = dense<[7, 42, 9]> : tensor<3xi32>, visibility_ = 0 : i64}> ({}) : () -> () loc("$FILE":5:18)
  "llvm.mlir.global"() <{addr_space = 0 : i32, constant, global_type = !llvm.array<7 x i8>, linkage = #llvm.linkage<internal>, sym_name = "message", value = "picked\0A", visibility_ = 0 : i64}> ({}) : () -> () loc("$FILE":6:11)
  "llvm.func"() <{CConv = #llvm.cconv<ccc>, function_type = !llvm.func<void ()>, linkage = #llvm.linkage<external>, sym_name = "md_rt_version_1", visibility_ = 0 : i64}> ({}) : () -> () loc("$FILE":4:1)
  "llvm.func"() <{CConv = #llvm.cconv<ccc>, function_type = !llvm.func<i32 (i32, ptr, ptr)>, linkage = #llvm.linkage<external>, sym_name = "md_rt_main", visibility_ = 0 : i64}> ({}) : () -> () loc("$FILE":4:1)
  "llvm.func"() <{CConv = #llvm.cconv<ccc>, function_type = !llvm.func<i32 (i32, ptr, i64)>, linkage = #llvm.linkage<external>, sym_name = "md_rt_write", visibility_ = 0 : i64}> ({}) : () -> () loc("$FILE":6:5)
  "llvm.func"() <{CConv = #llvm.cconv<ccc>, function_type = !llvm.func<i32 (ptr, i64)>, linkage = #llvm.linkage<internal>, sym_name = "pick#0", visibility_ = 0 : i64}> ({
  ^entry(%values: !llvm.ptr, %index: i64):
    %length = "llvm.mlir.constant"() <{value = 3 : i64}> : () -> i64 loc("$FILE":$LINE:$COLUMN)
    %zero = "llvm.mlir.constant"() <{value = 0 : i64}> : () -> i64 loc("$FILE":$LINE:$COLUMN)
    // Compare signed for the adjustment, then unsigned to reject both ends.
    %negative = "llvm.icmp"(%index, %zero) <{predicate = 2 : i64}> : (i64, i64) -> i1 loc("$FILE":$LINE:$COLUMN)
    %from_end = "llvm.add"(%index, %length) : (i64, i64) -> i64 loc("$FILE":$LINE:$COLUMN)
    %offset = "llvm.select"(%negative, %from_end, %index) : (i1, i64, i64) -> i64 loc("$FILE":$LINE:$COLUMN)
    %inside = "llvm.icmp"(%offset, %length) <{predicate = 6 : i64}> : (i64, i64) -> i1 loc("$FILE":$LINE:$COLUMN)
    "medusa.guard"(%inside)[^ok, ^bad] <{id = "$GUARD"}> : (i1) -> () loc("$FILE":$LINE:$COLUMN)
  ^ok:
    "medusa.access"() <{id = "$ACCESS", region = "$REGION", kind = "$KIND", guards = ["$GUARD"]}> : () -> () loc("$FILE":$LINE:$COLUMN)
    %place = "llvm.getelementptr"(%values, %offset) <{elem_type = i32, noWrapFlags = 0 : i32, rawConstantIndices = array<i32: -2147483648>}> : (!llvm.ptr, i64) -> !llvm.ptr loc("$FILE":$LINE:$COLUMN)
    %value = "llvm.load"(%place) <{ordering = 0 : i64}> {medusa.id = "$ACCESS"} : (!llvm.ptr) -> i32 loc("$FILE":$LINE:$COLUMN)
    "llvm.return"(%value) : (i32) -> () loc("$FILE":2:5)
  ^bad:
    "medusa.trap"(%index, %length) <{check = "index {} is out of range for length {}", text = "$OPERATION", file = "$FILE", line = $LINE : i32, column = $COLUMN : i32, kinds = array<i32: 0, 0>}> : (i64, i64) -> () loc("$FILE":$LINE:$COLUMN)
  }) {medusa.mode = "$MODE"} : () -> () loc("$FILE":1:1)
  "llvm.func"() <{CConv = #llvm.cconv<ccc>, function_type = !llvm.func<i32 ()>, linkage = #llvm.linkage<internal>, sym_name = "main#0", visibility_ = 0 : i64}> ({
    %values = "llvm.mlir.addressof"() <{global_name = @numbers}> : () -> !llvm.ptr loc("$FILE":5:18)
    %index = "llvm.mlir.constant"() <{value = $INDEX : i64}> : () -> i64 loc("$FILE":5:30)
    %value = "llvm.call"(%values, %index) <{CConv = #llvm.cconv<ccc>, TailCallKind = #llvm.tailcallkind<none>, callee = @"pick#0", fastmathFlags = #llvm.fastmath<none>, op_bundle_sizes = array<i32>, operandSegmentSizes = array<i32: 2, 0>}> : (!llvm.ptr, i64) -> i32 loc("$FILE":5:13)
    %message = "llvm.mlir.addressof"() <{global_name = @message}> : () -> !llvm.ptr loc("$FILE":6:11)
    %stream = "llvm.mlir.constant"() <{value = 1 : i32}> : () -> i32 loc("$FILE":6:5)
    %size = "llvm.mlir.constant"() <{value = 7 : i64}> : () -> i64 loc("$FILE":6:11)
    %written = "llvm.call"(%stream, %message, %size) <{CConv = #llvm.cconv<ccc>, TailCallKind = #llvm.tailcallkind<none>, callee = @md_rt_write, fastmathFlags = #llvm.fastmath<none>, op_bundle_sizes = array<i32>, operandSegmentSizes = array<i32: 3, 0>}> : (i32, !llvm.ptr, i64) -> i32 loc("$FILE":6:5)
    "llvm.return"(%value) : (i32) -> () loc("$FILE":7:5)
  }) {medusa.mode = "$MODE"} : () -> () loc("$FILE":4:1)
  "llvm.func"() <{CConv = #llvm.cconv<ccc>, function_type = !llvm.func<i32 (i32, ptr)>, linkage = #llvm.linkage<external>, sym_name = "$ENTRY", visibility_ = 0 : i64}> ({
  ^entry(%count: i32, %arguments: !llvm.ptr):
    %entry = "llvm.mlir.addressof"() <{global_name = @"main#0"}> : () -> !llvm.ptr loc("$FILE":4:1)
    %status = "llvm.call"(%count, %arguments, %entry) <{CConv = #llvm.cconv<ccc>, TailCallKind = #llvm.tailcallkind<none>, callee = @md_rt_main, fastmathFlags = #llvm.fastmath<none>, op_bundle_sizes = array<i32>, operandSegmentSizes = array<i32: 3, 0>}> : (i32, !llvm.ptr, !llvm.ptr) -> i32 loc("$FILE":4:1)
    "llvm.return"(%status) : (i32) -> () loc("$FILE":4:1)
  }) {medusa.mode = "$MODE"} : () -> () loc("$FILE":4:1)
}) {medusa.contract = {entries = ["$ENTRY"], capabilities = ["$CPU"]}} : () -> () loc("$FILE":1:1)
