#!/usr/bin/env python3
"""The showcase video's music: its tempo, its bars, and the excerpt the cut is laid on.

    python3 showcase-music.py <song> <bars> <drop-bar> <out.json>

Finds the beats (librosa's tracker), groups them into 4/4 bars on the phase whose beats carry the most onset
strength (the downbeats), measures each bar's loudness, and picks the run of `bars` whole bars whose bar
`drop-bar` (counted from 0) is the song's drop: the first of four bars at its full level after a build at least
4 dB quieter (the deepest such build), so the build lands on that bar. The bar lines are then counted, at the song's own steady tempo, from the moment the
drop strikes; the cut takes each shot's start and end from them.

Writes {tempo, bar_s, start_s, end_s, downbeats (seconds from the excerpt's start, bars + 1 of them), drop_s, ...}.
"""

import json
import sys

import librosa
import numpy as np


def steady_tempo(y, sr, anchor: float, near: float) -> float:
    """The song's one tempo, in BPM: of those within 3 % of `near`, the one whose beats, counted from about `anchor`,
    fall on the strongest onsets of the whole song. Refused when no tempo stands clear of the others."""
    hop = 64
    mel = librosa.power_to_db(librosa.feature.melspectrogram(y=y, sr=sr, n_fft=1024, hop_length=hop, n_mels=64))
    onset = librosa.onset.onset_strength(S=mel, sr=sr, hop_length=hop)
    t = librosa.frames_to_time(np.arange(len(onset)), sr=sr, hop_length=hop)

    def score(bpm: float) -> float:
        beat = 60 / bpm
        best = 0.0
        for shift in np.arange(-0.08, 0.081, 0.005):
            first = np.ceil((0 - anchor - shift) / beat)
            best = max(best, float(np.interp(anchor + shift + beat * np.arange(first, (t[-1] - anchor) / beat), t, onset).mean()))
        return best

    tempos = np.arange(near * 0.97, near * 1.03, 0.02)
    tempos = np.unique(np.round(np.concatenate([tempos, np.arange(np.ceil(tempos[0]), tempos[-1])]), 2))
    scores = np.array([score(b) for b in tempos])
    best = int(np.argmax(scores))
    if scores[best] < 2 * np.median(scores):
        raise SystemExit(f"no steady tempo near {near:.1f} BPM: the bars cannot be counted from the drop")
    return float(tempos[best])


def attack_near(y, sr, about: float, reach: float = 0.08) -> float:
    """The moment within `reach` seconds of `about` at which the song's level jumps the most."""
    step = int(sr * 0.002)
    times = np.arange(about - reach, about + reach, step / sr)
    level = lambda a, b: float(np.mean(y[max(0, int(a * sr)) : int(b * sr)] ** 2) + 1e-9)
    jump = [np.log(level(x, x + 0.02) / level(x - 0.04, x)) for x in times]
    return float(times[int(np.argmax(jump))])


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
    # The bar lines: the tracker's beats wander, and slip half a beat through a quiet passage, where these songs keep
    # one tempo. So the tempo is fitted to the whole song and the bars are counted from the drop's own attack.
    found = float(downbeats[drop])
    bpm = steady_tempo(y, sr, found, 240 / float(np.median(np.diff(downbeats))))
    attack = attack_near(y, sr, found)
    bar = 240 / bpm
    marks = np.array([attack + (i - drop_bar) * bar for i in range(bars + 1)])
    if marks[0] < 0 or marks[-1] > duration:
        raise SystemExit(f"{path}: the {bars} bars around its drop run past the song")
    return {
        "song": path,
        "duration_s": round(duration, 3),
        # The tempo fitted to the song.
        "tempo": round(bpm, 2),
        "tracker_tempo": round(tempo, 2),
        "bar_s": round(bar, 4),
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
