from pathlib import Path

import matplotlib.pyplot as plt
import pandas as pd

ROOT = Path(__file__).resolve().parents[1]
df = pd.read_csv(ROOT / "artifacts" / "integrator_comparison.csv")
euler = df[df["integrator"] == "Euler"].copy()
euler["frequency"] = 1.0 / euler["timestep"]
verlet = df[df["integrator"] == "Verlet"]

plt.rcParams.update({
    "font.family": "DejaVu Sans",
    "axes.titleweight": "bold",
    "axes.titlesize": 16,
    "axes.labelsize": 12,
    "xtick.labelsize": 11,
    "ytick.labelsize": 11,
})
fig, axes = plt.subplots(1, 2, figsize=(14, 6.8), facecolor="#F5F7FA")
fig.suptitle("Euler / Verlet: 4-second free-fall experiment", fontsize=23, fontweight="bold", color="#15304F", y=0.98)
for ax in axes:
    ax.set_facecolor("white")
    for spine in ax.spines.values():
        spine.set_color("#D8DEE6")
    ax.grid(True, color="#E7ECF1", linewidth=0.8)

axes[0].plot(euler["frequency"], euler["absolute_error"], color="#DE5833", marker="o", linewidth=2.8, markersize=8)
axes[0].set_title("Euler position error: approximately O(dt)")
axes[0].set_xlabel("Simulation frequency (Hz)")
axes[0].set_ylabel("Absolute position error after 4 s")
axes[0].set_xticks(euler["frequency"])
for x, y in zip(euler["frequency"], euler["absolute_error"]):
    axes[0].annotate(f"{y:.4f}", (x, y), xytext=(0, 10), textcoords="offset points", ha="center", color="#15304F")

axes[1].plot(euler["frequency"], euler["energy_drift"], color="#4191C4", marker="o", linewidth=2.8, markersize=8)
axes[1].set_title("Euler energy drift: constant gravity")
axes[1].set_xlabel("Simulation frequency (Hz)")
axes[1].set_ylabel("Absolute energy change after 4 s")
axes[1].set_xticks(euler["frequency"])
for x, y in zip(euler["frequency"], euler["energy_drift"]):
    axes[1].annotate(f"{y:.3f}", (x, y), xytext=(0, 10), textcoords="offset points", ha="center", color="#15304F")

note = (
    "Velocity Verlet (constant-gravity case)\n"
    f"Maximum position error: {verlet['absolute_error'].max():.2e}\n"
    f"Maximum energy drift: {verlet['energy_drift'].max():.2e}\n"
    "Values are at floating-point rounding scale."
)
fig.text(0.5, 0.055, note, ha="center", va="center", fontsize=12, color="#15304F",
         bbox={"boxstyle": "round,pad=0.65", "facecolor": "#E8F2F8", "edgecolor": "#B9D4E5"})
fig.text(0.98, 0.015, "Source: artifacts/integrator_comparison.csv · Rust physics-analysis", ha="right", fontsize=9, color="#5B6B7C")
fig.subplots_adjust(top=0.84, bottom=0.26, left=0.07, right=0.97, wspace=0.25)
fig.savefig(ROOT / "artifacts" / "integrator_comparison.png", dpi=160, facecolor=fig.get_facecolor())
print(ROOT / "artifacts" / "integrator_comparison.png")
