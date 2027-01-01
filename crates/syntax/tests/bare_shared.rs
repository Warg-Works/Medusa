//! `shared` and `weak` can stand alone as type arguments, as `type_name` allows, and are no path
//! (Appendix A).
//! @spec FR-1, NFR-2

mod formatting;
mod support;

use formatting::formatted;
use support::problems;

#[test]
fn alone_in_the_brackets_after_a_name() {
    for word in ["shared", "weak"] {
        for text in [
            "alias A = G[@]\n",
            "alias A = G[@, int]\n",
            "alias A = G[int, @]\n",
            "alias A = G[@,]\n",
            "alias A = G[@ | int]\n",
            "alias A = G[int | @]\n",
            "alias A = G[@?]\n",
            "alias A = G[@??]\n",
            "alias A = G[K=@]\n",
            "X = a[@]\n",
            "alias A[T = @] = T\n",
            "alias A[T = @?, U = @] = T\n",
        ] {
            let text = text.replace('@', word);
            assert_eq!(problems(&text), [""; 0], "{text}");
            let expected = text.replace(",]", "]");
            assert_eq!(formatted(&text), expected);
        }
    }
}

#[test]
fn elsewhere_they_stay_prefixes() {
    for (text, expected) in [
        ("X = [shared]\n", "M1012 1:12-1:13"),
        ("X = [weak]\n", "M1012 1:10-1:11"),
        ("X = f(shared)\n", "M1012 1:13-1:14"),
        ("X = shared\n", "M1012 1:11-1:11"),
        ("X = a[[shared]]\n", "M1012 1:14-1:15"),
        ("X = a[f(shared)]\n", "M1012 1:15-1:16"),
    ] {
        assert_eq!(problems(text), [expected], "{text}");
    }
    for text in ["X = a[shared x]\n", "X = [shared x]\n"] {
        assert_eq!(formatted(text), text);
    }
    // Directly in the brackets after a name `shared [` begins a type, whose layout has no space.
    assert_eq!(formatted("X = a[shared [1]]\n"), "X = a[shared[1]]\n");
}

#[test]
fn they_are_no_path() {
    for (text, expected) in [
        ("alias A = shared.X\n", "M1012 1:17-1:18"),
        ("alias A = weak.X\n", "M1012 1:15-1:16"),
        ("alias A = dyn shared.X\n", "M1012 1:21-1:22"),
        ("alias A = G[shared.X]\n", "M1012 1:19-1:20"),
        ("alias A = G[weak.X]\n", "M1012 1:17-1:18"),
        ("record R:\n    a: shared.X\n", "M1012 2:14-2:15"),
    ] {
        assert_eq!(problems(text), [expected], "{text}");
    }
}

#[test]
fn what_type_name_allows_stays_legal() {
    for text in [
        "alias A = shared[int]\n",
        "alias A = weak[int]?\n",
        "alias A = dyn shared\n",
        "alias A = shared\n",
        "alias A = G[shared[int]]\n",
        "alias A = G[dyn weak]\n",
    ] {
        assert_eq!(formatted(text), text);
    }
}
