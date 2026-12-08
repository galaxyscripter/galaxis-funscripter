import sys,cv2,numpy as np,mediapipe as mp,os
from mediapipe.tasks import python as mpp
from mediapipe.tasks.python import vision
clip,out=sys.argv[1:3]; M='/home/user/mt/'
hl=vision.HandLandmarker.create_from_options(vision.HandLandmarkerOptions(base_options=mpp.BaseOptions(model_asset_path=M+'hand_landmarker.task'),running_mode=vision.RunningMode.VIDEO,num_hands=2,min_hand_detection_confidence=.3,min_hand_presence_confidence=.3,min_tracking_confidence=.3))
pl=vision.PoseLandmarker.create_from_options(vision.PoseLandmarkerOptions(base_options=mpp.BaseOptions(model_asset_path=M+'pose_landmarker_lite.task'),running_mode=vision.RunningMode.VIDEO,num_poses=2))
cap=cv2.VideoCapture(clip); prev=None; i=0; S={k:[] for k in ('flow_y','flow_c','handL','handR','hand_any','nose','hips','wristL','wristR')}
while True:
  ok,f=cap.read()
  if not ok: break
  g=cv2.cvtColor(cv2.resize(f,(0,0),fx=.5,fy=.5),cv2.COLOR_BGR2GRAY)
  if prev is None: fy=fc=0.
  else:
    fl=cv2.calcOpticalFlowFarneback(prev,g,None,.5,3,15,3,5,1.2,0)[...,1]; h,w=fl.shape
    fy=float(np.median(fl)); fc=float(np.mean(fl[h//4:3*h//4,w//4:3*w//4]))-fy
  prev=g; S['flow_y'].append(fy); S['flow_c'].append(fc)
  im=mp.Image(image_format=mp.ImageFormat.SRGB,data=cv2.cvtColor(f,cv2.COLOR_BGR2RGB)); ts=int(i*1000/15)
  r=hl.detect_for_video(im,ts); hy={'Left':np.nan,'Right':np.nan}
  for lm,hd in zip(r.hand_landmarks,r.handedness): hy[hd[0].category_name]=float(np.mean([p.y for p in lm]))
  S['handL'].append(hy['Left']); S['handR'].append(hy['Right']); S['hand_any'].append(np.nanmean([hy['Left'],hy['Right']]) if not all(np.isnan(list(hy.values()))) else np.nan)
  p=pl.detect_for_video(im,ts)
  if p.pose_landmarks:
    q=p.pose_landmarks[0]; S['nose'].append(q[0].y); S['hips'].append((q[23].y+q[24].y)/2); S['wristL'].append(q[15].y); S['wristR'].append(q[16].y)
  else:
    for k in ('nose','hips','wristL','wristR'): S[k].append(np.nan)
  i+=1
np.savez(out,**{k:np.array(v,float) for k,v in S.items()})
