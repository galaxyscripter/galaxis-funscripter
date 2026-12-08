import sys,json,glob,cv2,mediapipe as mp
from mediapipe.tasks import python as mpp
from mediapipe.tasks.python import vision
lm=vision.HandLandmarker.create_from_options(vision.HandLandmarkerOptions(base_options=mpp.BaseOptions(model_asset_path='hand_landmarker.task'),num_hands=2,min_hand_detection_confidence=0.3,min_hand_presence_confidence=0.3))
for v in ('v1','v2'):
    res={}
    for f in sorted(glob.glob(f'{v}/*.jpg')):
        im=cv2.cvtColor(cv2.imread(f),cv2.COLOR_BGR2RGB)
        r=lm.detect(mp.Image(image_format=mp.ImageFormat.SRGB,data=im))
        res[int(f[-10:-4])]=[[(p.x,p.y) for p in h] for h in r.hand_landmarks]
    json.dump(res,open(f'mp_{v}.json','w')); print(v,len(res),sum(1 for x in res.values() if x))
