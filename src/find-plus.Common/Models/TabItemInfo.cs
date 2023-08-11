

namespace find_plus.Common.Models
{
    public class TabItemInfo<T>
    {

        public TabHeaderInfo Header { get; set; }

        public T Content { get; set; }
    }
}
