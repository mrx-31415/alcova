// Which scaler settings reproduce ffmpeg's pictures exactly.
#include "../../csrc/video.c"
#include <stdio.h>
int main(int c,char**a){ Video*v;int w,h,ro; if(video_open(a[1],&v,&w,&h,&ro)<0) return 1; double d=atof(a[2]); int H=av_rescale(160,h,(int64_t)w*2)*2; double t=.05*d+7*(.9*d/25);
 video_at(v,(int64_t)(t*1e6),0); AVFrame*f=v->frame; printf("cs %d range %d chroma %d prim %d trc %d fmt %d; ",f->colorspace,f->color_range,f->chroma_location,f->color_primaries,f->color_trc,f->format);
 size_t N=160*H*3; uint8_t*q=malloc(N),*b=malloc(N); char cmd[4096]; setenv("P",a[1],1); snprintf(cmd,sizeof cmd,"ffmpeg -v error -threads 1 -ss %.6f -i \"$P\" -frames:v 1 -vf scale=160:-2 -c:v bmp -f rawvideo - | ffmpeg -v error -f bmp_pipe -i - -pix_fmt bgr24 -f rawvideo -",t); FILE*p=popen(cmd,"r"); size_t n=fread(q,1,N,p); pclose(p); if(n!=N){printf("ref %zu\n",n);return 1;}
 int fl[]={SWS_BICUBIC,SWS_BICUBIC|SWS_ACCURATE_RND,SWS_BICUBIC|SWS_FULL_CHR_H_INT,SWS_BICUBIC|SWS_ACCURATE_RND|SWS_FULL_CHR_H_INT,SWS_BICUBIC|SWS_ACCURATE_RND|SWS_FULL_CHR_H_INT|SWS_BITEXACT}; 
 for(int cs=0;cs<2;cs++) for(int pos=0;pos<3;pos++) for(int i=0;i<5;i++){ SwsContext*s=sws_alloc_context(); s->flags=fl[i]; s->src_w=w;s->src_h=h;s->src_format=f->format;s->dst_w=160;s->dst_h=H;s->dst_format=AV_PIX_FMT_BGR24; 
  if(pos==1){s->src_v_chr_pos=128;s->src_h_chr_pos=-513;} if(pos==2){s->src_v_chr_pos=128;s->src_h_chr_pos=0;}
  if(sws_init_context(s,0,0)<0)continue; const int*co=sws_getCoefficients(cs? (f->colorspace==2?5:f->colorspace):5); sws_setColorspaceDetails(s,co,f->color_range==2,sws_getCoefficients(5),1,0,1<<16,1<<16);
  uint8_t*o[4]={b};int ls[4]={160*3}; static uint8_t tmp[400*400*3+64]; o[0]=tmp; sws_scale(s,(const uint8_t*const*)f->data,f->linesize,0,h,o,ls); int m=0; for(size_t k=0;k<N;k++){int e=abs(tmp[k]-q[k]); if(e>m)m=e;} printf("%d ",m); sws_free_context(&s);} puts(""); return 0;}
