using System;
using System.Collections.Generic;
using System.Drawing;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Search.Common
{
	public interface IImageOcr
	{

		void Init();

		void Process<T>(Bitmap imageStream, ref T result);
	}
}
