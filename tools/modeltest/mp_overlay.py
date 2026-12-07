"""Draw MediaPipe hand landmarks/boxes on a clip (untracked stretch) and write an mp4. usage: mp_overlay.py frames_dir task out.mp4 fps"""
import sys, glob, cv2, mediapipe as mp
from mediapipe.tasks import python as mpp
from mediapipe.tasks.python import vision
d, task, out, fps = sys.argv[1], sys.argv[2], sys.argv[3], float(sys.argv[4])
lm = vision.HandLandmarker.create_from_options(vision.HandLandmarkerOptions(base_options=mpp.BaseOptions(model_asset_path=task), num_hands=2,
    min_hand_detection_confidence=0.3, min_hand_presence_confidence=0.3))
files = sorted(glob.glob(d + '/*.jpg')); im0 = cv2.imread(files[0]); H, W = im0.shape[:2]
vw = cv2.VideoWriter(out + '.raw.mp4', cv2.VideoWriter_fourcc(*'mp4v'), fps, (W, H))
for f in files:
    im = cv2.imread(f)
    r = lm.detect(mp.Image(image_format=mp.ImageFormat.SRGB, data=cv2.cvtColor(im, cv2.COLOR_BGR2RGB)))
    for h in r.hand_landmarks:
        xs = [p.x * W for p in h]; ys = [p.y * H for p in h]
        cv2.rectangle(im, (int(min(xs)), int(min(ys))), (int(max(xs)), int(max(ys))), (0, 255, 0), 2)
        for x, y in zip(xs, ys): cv2.circle(im, (int(x), int(y)), 2, (0, 200, 255), -1)
    vw.write(im)
vw.release()
