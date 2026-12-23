# Example programs and diagnostics (B.1, B.2, B.4)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### Appendix B. Examples and conformance

#### B.1 Gradebook

Single-file program. An empty grade list yields `None`. Zero remains a valid grade.

```medusa
type Grade: f64:
    where 0.0 <= value <= 100.0

record Student:
    id: u32
    name: str
    grades: list[Grade]

component Gradebook:
    student: Student

    public:
        write fn add(score: Grade):
            self.student.grades.append(score)

        fn average() -> f64?:
            if len(self.student.grades) == 0:
                return None
            return Some(mean(self.student.grades))

        fn report():
            match self.average():
                case Some(score):
                    print($"{self.student.name}: {score:.2f}")
                case None:
                    print($"{self.student.name}: no grades")

fn main():
    book = Gradebook(Student(id=7, name="Stacy", grades=[]))
    book.report()
    book.add(Grade(84.0))
    book.add(Grade(96.0))
    book.report()
```

Expected standard output

```text
Stacy: no grades
Stacy: 90.00
```

Reject `book.add(Grade(101.0))` at compile time. `Grade.try_from(101.0)` instead returns `Err` (2.2.1).

#### B.2 Linear regression with a held-out set

Single-file program. Compute both gradients from the same residuals before updating either parameter (10.4).

```medusa
record Parameters:
    slope: f64 = 0.0
    bias: f64 = 0.0

fn predict[N](p: Parameters, x: tensor[f64, (N,)]) -> tensor[f64, (N,)]:
    return p.slope * x + p.bias

fn train[N](write p: Parameters, x: tensor[f64, (N,)], y: tensor[f64, (N,)]):
    RATE: f64 = 0.1
    for epoch in 0 to 80:
        residual = predict(p, x) - y
        ds = 2.0 * mean(residual * x)
        db = 2.0 * mean(residual)
        p.slope -= RATE * ds
        p.bias -= RATE * db

fn main(target=hybrid):
    x = tensor.from_list[f64]([-3.0, -1.0, 1.0, 3.0])
    y = tensor.from_list[f64]([-5.0, -1.0, 3.0, 7.0])
    model = Parameters()
    train(model, x, y)

    test_x = tensor.from_list[f64]([0.0, 2.0, 4.0])
    test_y = tensor.from_list[f64]([1.0, 5.0, 9.0])
    errors = predict(model, test_x) - test_y
    mse = mean(errors * errors)

    print($"slope = {model.slope:.6f}")
    print($"bias = {model.bias:.6f}")
    print($"test passed = {mse < 1e-12}")
```

Expected standard output

```text
slope = 2.000000
bias = 1.000000
test passed = True
```

In exact arithmetic the first update gives slope 2 and bias 0.2. The remaining bias error falls by a factor of 0.8 per step. After 80 steps, the held-out mean squared error is `0.8**160`, approximately `3.12e-16`. Test against `1e-12`.

#### B.4 Diagnostics

Example diagnostics for OWN06, OBJ03 and VER03. Codes are illustrative.

```text
M3102  Cannot replace num while old borrows it
  loan begins    old = borrow read num
  replacement    num = f32(num)
  last use       print(old)
  suggestion     Move the conversion after the last use of old.

M4210  Two traits provide reset
  candidates     LossTracker.reset and AccuracyTracker.reset
  suggestion     Qualify this call, select one method with use,
                 or define an override that invokes both in the intended order.

M7101  Counterexample for tests.percent.check_remaining
  input          p = Percent(0)
  call           remaining(p) returned 0
  failed         assert(p + remaining(p) == 100)
  actual         0 + 0 == 100 is false
```
