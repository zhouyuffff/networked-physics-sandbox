from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

root = Path(__file__).resolve().parents[1]
source = root / "artifacts" / "ppt-preview"
files = sorted(source.glob("page-*.png"), key=lambda p: int(p.stem.split("-")[1]))
thumb_w, thumb_h = 480, 270
margin, label_h, cols = 18, 28, 3
rows = (len(files) + cols - 1) // cols
sheet = Image.new("RGB", (margin + cols * (thumb_w + margin), margin + rows * (thumb_h + label_h + margin)), "#D9D9D9")
draw = ImageDraw.Draw(sheet)
for index, file in enumerate(files):
    image = Image.open(file).convert("RGB")
    image.thumbnail((thumb_w, thumb_h), Image.Resampling.LANCZOS)
    x = margin + (index % cols) * (thumb_w + margin)
    y = margin + (index // cols) * (thumb_h + label_h + margin)
    sheet.paste(image, (x, y))
    draw.text((x + 4, y + thumb_h + 5), f"Page {index + 1}", fill="#202824")
out = root / "artifacts" / "ppt-contact-sheet.jpg"
sheet.save(out, quality=88, optimize=True)
print(out)
