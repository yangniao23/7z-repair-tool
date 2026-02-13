import os
import sys
from PIL import Image, ExifTags
from datetime import datetime

directory = "recovered_bruteforce"

if not os.path.exists(directory):
    print(f"Directory '{directory}' not found.")
    sys.exit(1)

files = [f for f in os.listdir(directory) if f.lower().endswith(('.jpg', '.jpeg'))]
files.sort()

print(f"Found {len(files)} JPEG files in {directory}.")

renamed_count = 0
skipped_count = 0
error_count = 0

for filename in files:
    old_path = os.path.join(directory, filename)
    try:
        with Image.open(old_path) as img:
            exif_data = img._getexif()
            if not exif_data:
                # print(f"No Exif data for {filename}, skipping.")
                skipped_count += 1
                continue

            # map tags
            exif = {
                ExifTags.TAGS[k]: v
                for k, v in exif_data.items()
                if k in ExifTags.TAGS
            }

            date_str = exif.get("DateTimeOriginal") or exif.get("DateTimeDigitized") or exif.get("DateTime")

            if not date_str:
                # print(f"No date found in Exif for {filename}, skipping.")
                skipped_count += 1
                continue
            
            # format: YYYY:MM:DD HH:MM:SS
            try:
                dt = datetime.strptime(date_str, "%Y:%m:%d %H:%M:%S")
                new_basename = dt.strftime("%Y%m%d_%H%M%S")
            except ValueError:
                # print(f"Invalid date format '{date_str}' in {filename}, skipping.")
                skipped_count += 1
                continue

            new_filename = new_basename + ".jpg"
            new_path = os.path.join(directory, new_filename)
            
            # Handle duplicates
            counter = 1
            while os.path.exists(new_path) and new_path != old_path:
                new_filename = f"{new_basename}_{counter}.jpg"
                new_path = os.path.join(directory, new_filename)
                counter += 1
            
            if old_path != new_path:
                os.rename(old_path, new_path)
                print(f"Renamed: {filename} -> {new_filename}")
                renamed_count += 1
            else:
                skipped_count += 1

    except Exception as e:
        print(f"Error processing {filename}: {e}")
        error_count += 1

print("-" * 40)
print(f"Total files: {len(files)}")
print(f"Renamed: {renamed_count}")
print(f"Skipped (no date/exif or same name): {skipped_count}")
print(f"Errors: {error_count}")
