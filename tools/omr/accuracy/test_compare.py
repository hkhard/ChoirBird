#!/usr/bin/env python3
"""Checks of the comparer itself: python tools/omr/accuracy/test_compare.py"""
import unittest

from compare import align, bars_per_strip, judge, judge_same, staves, token_bars, uneven


def xml(*bars, beats=4):
    body = ""
    for i, b in enumerate(bars):
        head = f"<attributes><divisions>1</divisions><time><beats>{beats}</beats><beat-type>4</beat-type></time></attributes>" if i == 0 else ""
        notes = "".join(
            f"<note><pitch><step>{s}</step><octave>{o}</octave></pitch><duration>{d}</duration><voice>1</voice></note>"
            for s, o, d in b)
        body += f'<measure number="{i + 1}">{head}{notes}</measure>'
    return f'<score-partwise><part id="P1">{body}</part></score-partwise>'


A = [("C", 4, 4)]
B = [("D", 4, 2), ("E", 4, 2)]
C = [("F", 4, 4)]
D = [("G", 4, 1), ("A", 4, 3)]


def notes(x):
    return [b["notes"] for b in staves(x)[0]]


class Compare(unittest.TestCase):
    def test_lib_10_the_same_music_is_all_right(self):
        t = notes(xml(A, B, C, D))
        self.assertEqual(judge(t, t), ([True] * 4, []))

    def test_lib_10_one_wrong_pitch_is_one_wrong_bar(self):
        r = notes(xml(A, [("D", 4, 2), ("F", 4, 2)], C, D))
        self.assertEqual(judge(r, notes(xml(A, B, C, D))), ([True, False, True, True], []))

    def test_lib_10_a_wrong_length_is_a_wrong_bar(self):
        r = notes(xml(A, [("D", 4, 1), ("E", 4, 3)], C, D))
        self.assertEqual(judge(r, notes(xml(A, B, C, D)))[0], [True, False, True, True])

    def test_lib_10_a_lost_bar_does_not_spoil_the_rest(self):
        r = notes(xml(A, C, D))
        self.assertEqual(judge(r, notes(xml(A, B, C, D))), ([True] * 3, [1]))

    def test_lib_10_a_staff_an_octave_off_is_right(self):
        r = notes(xml(*[[(s, o + 1, d) for s, o, d in b] for b in (A, B, C, D)]))
        self.assertEqual(judge(r, notes(xml(A, B, C, D)))[0], [True] * 4)

    def test_lib_10_a_bar_that_does_not_add_up_is_short(self):
        s = staves(xml(A, [("D", 4, 2)], C))[0]
        self.assertEqual([b["short"] for b in s], [False, True, False])

    def test_lib_10_a_pickup_bar_is_not_short(self):
        s = staves(xml([("D", 4, 1)], A, [("D", 4, 3)]))[0]
        self.assertEqual([b["short"] for b in s], [False, False, False])

    def test_lib_10_a_short_bar_is_uneven_only_if_one_staff_is_short(self):
        full, half = [("D", 4, 4)], [("D", 4, 2)]
        a, b, c = (staves(xml(A, x, C))[0] for x in (half, half, full))
        self.assertEqual(uneven([a, b]), [[False] * 3] * 2)
        self.assertEqual(uneven([a, c]), [[False, True, False]] * 2)

    def test_lib_10_a_missed_bar_line_marks_its_own_system_only(self):
        a, b = staves(xml(A, C, A, C))[0], staves(xml(A, A, C))[0]
        self.assertEqual(uneven([a, b], [[(0, 2), (1, 2)], [(0, 1), (1, 2)]]),
                         [[True, True, False, False], [True, False, False]])

    def test_lib_10_two_readings_that_differ_say_where(self):
        a, b = notes(xml(A, B, C)), notes(xml(A, D, C))
        self.assertEqual(judge_same(a, b)[0], [True, False, True])

    def test_lib_10_align_is_empty_for_nothing(self):
        self.assertEqual(align([], []), [])

    def test_lib_10_probability_goes_to_its_own_bar_and_a_key_to_all(self):
        def strip(key):
            return [{"staff": 0, "tokens": ["keySignature_0 . . . . .", "note_1 C4 _ _ _ upper", "barline . . . . .",
                                            "note_1 D4 _ _ _ upper", "barline . . . . ."],
                     "sure": [[key] * 4, [1] * 4, [1] * 4, [1, 0.6, 1, 1], [1] * 4]}]
        self.assertEqual(dict(token_bars(strip(1.0), lambda *_: 1)), {0: [1.0, 0.6]})
        self.assertEqual(dict(token_bars(strip(0.5), lambda *_: 1)), {0: [0.5, 0.5]})

    def test_lib_10_a_repeat_that_opens_a_line_is_not_a_bar(self):
        t = ["repeatStart . . . . .", "note_1 C4 _ _ _ upper", "repeatStart . . . . .",
             "note_1 D4 _ _ _ upper", "repeatEnd . . . . ."]
        strips = [{"staff": 0, "system": 0, "tokens": t, "sure": [[1] * 4] * 5}]
        self.assertEqual(dict(bars_per_strip(strips)), {0: [(0, 2)]})
        self.assertEqual(len(token_bars(strips, lambda *_: 1)[0]), 2)


if __name__ == "__main__":
    unittest.main()
