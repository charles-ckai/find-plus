using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Common
{
	public interface IContentView
	{
		public void GoToLine(int number);

		public void GoToPage(int page);
	}
}
