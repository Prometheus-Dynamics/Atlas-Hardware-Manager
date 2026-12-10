#!/usr/bin/env python3
"""The showcase video's music: its tempo, its bars, and the excerpt the cut is laid on.

    python3 showcase-music.py <song> <bars> <drop-bar> <out.json>

Finds the beats (librosa's tracker), groups them into 4/4 bars on the phase whose beats carry the most onset
strength (the downbeats), measures each bar's loudness, and picks the run of `bars` whole bars whose bar
`drop-bar` (counted from 0) is the song's drop: the first of four bars at its full level after a build at least
4 dB quieter (the deepest such build), so the build lands on that bar. The cut takes each section's start and end from those downbeat times, so its cuts stay on the song's bars even
where the tempo drifts.

Writes {tempo, bar_s, start_s, end_s, downbeats (seconds from the excerpt's start, bars + 1 of them), drop_s, ...}.
"""

import json
import sys

import librosa
import numpy as np


def analyse(path: str, bars: int, drop_bar: int) -> dict:
    y, sr = librosa.load(path, sr=22050, mono=True)
    duration = len(y) / sr
    hop = 512
    onset = librosa.onset.onset_strength(y=y, sr=sr, hop_length=hop)
    tempo, beat_frames = librosa.beat.beat_track(onset_envelope=onset, sr=sr, hop_length=hop, units="frames")
    tempo = float(np.atleast_1d(tempo)[0])
    beats = librosa.frames_to_time(beat_frames, sr=sr, hop_length=hop)
    if len(beats) < 4 * (bars + 1):
        raise SystemExit(f"{path}: {len(beats)} beats found, too few for {bars} bars")

    # The tracker can lock half a beat off (onto the hats): of the grid and the grid moved half a beat, keep the one
    # on the kicks (onsets below 150 Hz), then put each beat on its kick (the strongest low onset within 70 ms).
    low = librosa.onset.onset_strength(
        S=librosa.power_to_db(librosa.feature.melspectrogram(y=y, sr=sr, hop_length=hop, n_mels=16, fmax=150)),
        sr=sr,
        hop_length=hop,
    )
    low_t = librosa.frames_to_time(np.arange(len(low)), sr=sr, hop_length=hop)

    def low_at(times, reach=0.06):
        """The strongest low onset within `reach` seconds of each time (an onset is sharp; the grid may lag it)."""
        out = []
        for t in np.atleast_1d(times):
            i0, i1 = np.searchsorted(low_t, [t - reach, t + reach])
            out.append(low[i0:i1].max() if i1 > i0 else 0.0)
        return np.array(out)

    half = float(np.median(np.diff(beats))) / 2
    if low_at(beats + half).mean() > low_at(beats).mean():
        beats = beats + half
    snap = 0.07
    beats = np.array([
        low_t[i0 + int(np.argmax(low[i0:i1]))] if i1 > i0 else b
        for b in beats
        for i0, i1 in [(int(np.searchsorted(low_t, b - snap)), int(np.searchsorted(low_t, b + snap)))]
    ])
    # An onset envelope frame trails the sound it marks by one hop (spectral flux against the frame before).
    beats = beats - hop / sr
    beats = beats[(beats >= 0) & (beats < duration)]

    # The downbeat phase: of the four, the one whose beats are the strongest kicks on average.
    strength = low_at(beats)
    phase = int(np.argmax([strength[p::4].mean() for p in range(4)]))
    downbeats = beats[phase::4]

    # Each bar's loudness (RMS in dB), from one downbeat to the next.
    rms = librosa.feature.rms(y=y, hop_length=hop)[0]
    rms_t = librosa.frames_to_time(np.arange(len(rms)), sr=sr, hop_length=hop)
    loud = np.array(
        [20 * np.log10(rms[(rms_t >= a) & (rms_t < b)].mean() + 1e-9) for a, b in zip(downbeats[:-1], downbeats[1:])]
    )

    # The drop: the first bar of a run of four at the song's full level (within 3 dB of its loud bars, the 90th
    # percentile) after four bars at least 4 dB quieter, the build. Of those, the deepest build wins. Only when the
    # song has none, the biggest rise over the four bars before.
    full = float(np.percentile(loud, 90))
    best = None
    for start in range(0, len(downbeats) - bars - 1):
        drop = start + drop_bar
        if drop < 4 or drop + 4 > len(loud):
            continue
        build = loud[drop - 4 : drop].mean()
        if loud[drop : drop + 4].min() >= full - 3 and build <= full - 4:
            depth = full - build
            if best is None or depth > best[1]:
                best = (start, depth)
    if best is None:
        for start in range(0, len(downbeats) - bars - 1):
            drop = start + drop_bar
            if drop < 4 or drop + 4 > len(loud):
                continue
            rise = loud[drop : drop + 4].mean() - loud[drop - 4 : drop].mean()
            if best is None or rise > best[1]:
                best = (start, rise)
    if best is None:
        raise SystemExit(f"{path}: no {bars}-bar excerpt with a drop at bar {drop_bar}")
    start, _ = best
    drop = start + drop_bar
    rise = loud[drop : drop + 4].mean() - loud[drop - 4 : drop].mean()
    marks = downbeats[start : start + bars + 1]
    return {
        "song": path,
        "duration_s": round(duration, 3),
        # The tempo from the bars (the tracker's own estimate can be off where its grid is not).
        "tempo": round(240 / float(np.median(np.diff(downbeats))), 2),
        "tracker_tempo": round(tempo, 2),
        "bar_s": round(float(np.median(np.diff(downbeats))), 4),
        "bars": bars,
        "drop_bar": drop_bar,
        "drop_rise_db": round(float(rise), 2),
        "start_s": round(float(marks[0]), 4),
        "end_s": round(float(marks[-1]), 4),
        "drop_s": round(float(marks[drop_bar] - marks[0]), 4),
        "downbeats": [round(float(t - marks[0]), 4) for t in marks],
        "bar_loudness_db": [round(float(x), 1) for x in loud[start : start + bars]],
    }


if __name__ == "__main__":
    if len(sys.argv) != 5:
        raise SystemExit(__doc__)
    song, bars, drop_bar, out = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
    result = analyse(song, bars, drop_bar)
    with open(out, "w") as f:
        json.dump(result, f, indent=1)
    print(json.dumps({k: v for k, v in result.items() if k not in ("downbeats", "bar_loudness_db")}))
