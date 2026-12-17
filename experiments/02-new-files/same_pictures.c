// Are our frames bit-identical to those of the ffmpeg program? Phashes depend on it.
#include "../../csrc/video.c"
#include <stdio.h>
#include <sys/time.h>
static double now(){struct timeval t;gettimeofday(&t,0);return t.tv_sec+t.tv_usec/1e6;}
int main(int c,char**a){ Video*v;int w,h,ro; double t0=now(); int r=video_open(a[1],&v,&w,&h,&ro); if(r<0){printf("open %d\n",r);return 1;}
 double d=atof(a[2]); int H=av_rescale(160,h,(int64_t)w*2)*2; double t1=now(); printf("open %.0f ms  ",(t1-t0)*1e3);
 uint8_t*b=malloc(160*H*3),*q=malloc(160*H*3+4096); int bad=0,maxd=0,miss=0; double te=0;
 for(int i=0;i<25;i++){ double t=.05*d+i*(.9*d/25); char cmd[4096]; double s=now(); r=video_at(v,(int64_t)(t*1e6),0); if(r>=0) r=video_scale(v,0,160,H,b); te+=now()-s; if(r<0){miss++;continue;}
  if(i%4==0){ setenv("P",a[1],1); snprintf(cmd,sizeof cmd,"ffmpeg -v error -threads 1 -ss %.6f -i \"$P\" -frames:v 1 -vf scale=160:-2 -pix_fmt bgr24 -f rawvideo -",t); FILE*f=popen(cmd,"r"); size_t n=fread(q,1,160*H*3,f); pclose(f); if(n!=160*H*3){miss++;continue;} int m=0; for(size_t k=0;k<n;k++){int e=abs(b[k]-q[k]); if(e>m)m=e;} if(m)bad++; if(m>maxd)maxd=m; } }
 printf("25 exact %.0f ms  differing %d/7 max diff %d missing %d  ",te*1e3,bad,maxd,miss);
 double s=now(); for(int i=0;i<81;i++){ video_at(v,(int64_t)(i*d/81*1e6),1); video_scale(v,0,160,H,b);} printf("81 keyframes %.0f ms\n",(now()-s)*1e3); return 0;}
